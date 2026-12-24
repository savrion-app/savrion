//! Updates use the signed lists attached to the latest GitHub release: one list for each platform, all signed with the same
//! offline key (docs/RELEASE.md).

/// The folder with the list and the setup programs, with `/` at the end. On GitHub:
/// `https://github.com/<owner>/<repository>/releases/latest/download/`
const RELEASES: &str = "https://github.com/savrion-app/savrion/releases/latest/download/";
/// The public half of the key that signs new versions, as `node packaging/release.mjs key` prints it. One key only: a new key
/// comes with a new name for its lists, see LIST. `node packaging/release.mjs trust <public half>` changes both.
const KEYS: &[&str] = &[
    "20a426e4cae15747d32d6e1c4aa6a00cb0c5d7bda60b4605ef152925721c856192d57911afe1bc5e414a97ab1ccbbf2f8b1d604ab9c3807eb558141da73e5399",
];

/// How the name of the list ends that this key signs. The copies up to 0.2.0 read `.txt` and know only the first key, so a
/// later release also has those lists, signed with that key, and those copies can always go to the newest version. A copy with the
/// second key reads `.2.txt` and trusts nothing of the first key. packaging/release.mjs reads both lines.
const LIST: &str = ".txt";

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
        format!("{}{LIST}", self.platform)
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
    use super::super::portable::tests::{sign, test_key};
    use super::super::release::{self, Version};
    use super::super::{deb, here};
    use super::*;
    use p256::ecdsa::SigningKey;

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

    /// A wrong letter in the key would leave every copy without updates for good, and it is seen too late.
    #[test]
    fn this_program_trusts_one_real_key() {
        let [key] = KEYS else {
            panic!("one key, or the one before it still counts")
        };
        assert!(key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        let bytes: Vec<u8> = (0..key.len() / 2)
            .map(|i| u8::from_str_radix(&key[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        // Nearly every mistake gives a point that isn't on the curve.
        assert!(
            p256::ecdsa::VerifyingKey::from_sec1_bytes(&[&[4], &bytes[..]].concat()).is_ok(),
            "not a key: {key}"
        );
    }

    const DEB: &[u8] = b"!<arch>\ndebian-binary and the rest";

    fn list(key: &SigningKey, version: &str) -> Vec<u8> {
        let mut sum = here::Sum::new().unwrap();
        sum.add(DEB);
        let json = format!(
            r#"{{"what":"savrion linux-x64-deb","version":"{version}","file":"Savrion-linux-x64.deb","size":{},"sha256":"{}"}}"#,
            DEB.len(),
            here::hex(&sum.done().unwrap())
        );
        format!("{}\n{json}", sign(key, json.as_bytes())).into_bytes()
    }

    /// The list counts for a copy with these keys, as the window reads it.
    fn reads(list: &[u8], keys: &[String]) -> bool {
        release::read(list, "linux-x64-deb", keys, here::signed).is_some()
    }

    /// The whole way that ends in an install: the signature, a newer version, and the sum.
    fn installs(list: &[u8], keys: &[String], mine: Version) -> bool {
        let (d, mut sent) = (tempfile::tempdir().unwrap(), vec![]);
        deb::send(&mut sent, list, &mut &DEB[..]).unwrap();
        deb::receive(&mut &sent[..], d.path(), keys, mine).is_ok()
    }

    // Here 0.2.0 stands for the first version with the new key. All keys are made in these tests.

    #[test]
    fn an_old_copy_goes_to_any_newer_version_with_the_old_key_only() {
        let ((old, old_public), (new, _)) = (test_key(), test_key());
        let released = [old_public];
        for mine in [(0, 1, 1), (0, 1, 2)] {
            for v in ["0.2.0", "0.2.1", "0.10.0"] {
                assert!(installs(&list(&old, v), &released, mine), "{v}");
                assert!(!reads(&list(&new, v), &released), "{v}");
            }
        }
    }

    /// Whatever the other key signs, and under whatever name it comes in.
    #[test]
    fn a_new_copy_takes_only_what_the_new_key_signed() {
        let ((old, _), (new, new_public), (stranger, _)) = (test_key(), test_key(), test_key());
        let (next, mine) = ([new_public], (0, 2, 0));
        assert!(installs(&list(&new, "0.2.1"), &next, mine));
        for v in ["0.1.2", "0.2.0", "0.2.1", "9.0.0", "999999.0.0"] {
            for key in [&old, &stranger] {
                assert!(!reads(&list(key, v), &next), "{v}");
                assert!(!installs(&list(key, v), &next, mine), "{v}");
            }
        }
    }

    #[test]
    fn the_same_or_an_older_version_installs_nothing() {
        let (key, public) = test_key();
        for v in ["0.2.0", "0.1.99", "0.1.2"] {
            assert!(reads(&list(&key, v), std::slice::from_ref(&public)), "{v}");
            assert!(
                !installs(&list(&key, v), std::slice::from_ref(&public), (0, 2, 0)),
                "{v}"
            );
        }
    }

    #[test]
    fn a_changed_list_counts_for_nothing() {
        let ((old, _), (new, new_public)) = (test_key(), test_key());
        let next = [new_public];
        let text = String::from_utf8(list(&new, "0.2.0")).unwrap();
        assert!(!reads(text.replace("0.2.0", "0.2.1").as_bytes(), &next));
        // The signature of the old list over the text of the new one.
        let (a, b) = (list(&old, "0.2.1"), list(&new, "0.2.1"));
        assert!(!reads(&[&a[..129], &b[129..]].concat(), &next));
    }
}
