//! Updates use the signed lists attached to the latest GitHub release: one list for each platform, all signed with the same
//! offline key (docs/RELEASE.md).

use super::release::{Key, Version, version};

/// The folder with the list and the setup programs, with `/` at the end. On GitHub:
/// `https://github.com/<owner>/<repository>/releases/latest/download/`
const RELEASES: &str = "https://github.com/savrion-app/savrion/releases/latest/download/";
/// The public half of the key that signs new versions, as `node packaging/release.mjs key` prints it, with None. packaging/
/// release.mjs reads this too.
///
/// While a new key takes over there is a second line: the old key with `Some("<version>")`, the first version that knows the
/// new key. Older copies only know the old key, so it must sign exactly that version. The copies that have the new key then
/// see a list that is signed for what they are already, and nothing newer from the old key counts. See docs/RELEASE.md.
const KEYS: &[(&str, Option<&str>)] = &[(
    "20a426e4cae15747d32d6e1c4aa6a00cb0c5d7bda60b4605ef152925721c856192d57911afe1bc5e414a97ab1ccbbf2f8b1d604ab9c3807eb558141da73e5399",
    None,
)];

/// The keys inside this program.
pub fn keys() -> Vec<Key> {
    trusted(KEYS, super::mine())
}

/// A key that another one took over from never brings anything newer than this copy (`mine`), also when its version in KEYS is
/// too high by mistake. A version that can't be read counts as none at all.
fn trusted(keys: &[(&str, Option<&str>)], mine: Version) -> Vec<Key> {
    keys.iter()
        .map(|(public, last)| Key {
            public: (*public).to_owned(),
            last: last.map(|v| version(v).unwrap_or_default().min(mine)),
        })
        .collect()
}

#[derive(Clone)]
pub struct Source {
    pub at: String,
    pub keys: Vec<Key>,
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
            keys: keys(),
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
        keys: vec![Key::new(key)],
        every: std::time::Duration::from_millis(
            parts.next().and_then(|n| n.parse().ok()).unwrap_or(1000),
        ),
        platform,
    })
}

#[cfg(test)]
mod tests {
    use super::super::portable::tests::{sign, test_key};
    use super::super::{deb, here, release};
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

    /// A wrong letter in KEYS would leave every copy without updates for good, and it is seen too late.
    #[test]
    fn the_keys_in_this_program_are_real_and_one_signs_new_versions() {
        for (public, last) in KEYS {
            assert!(
                public
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "{public}"
            );
            let bytes: Vec<u8> = (0..public.len() / 2)
                .map(|i| u8::from_str_radix(&public[2 * i..2 * i + 2], 16).unwrap())
                .collect();
            // Nearly every mistake gives a point that isn't on the curve.
            assert!(
                p256::ecdsa::VerifyingKey::from_sec1_bytes(&[&[4], &bytes[..]].concat()).is_ok(),
                "not a key: {public}"
            );
            assert!(last.is_none_or(|v| version(v).is_some()), "{last:?}");
            assert_eq!(KEYS.iter().filter(|(k, _)| k == public).count(), 1);
        }
        assert_eq!(KEYS.iter().filter(|(_, last)| last.is_none()).count(), 1);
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
    fn reads(list: &[u8], keys: &[Key]) -> bool {
        release::read(list, "linux-x64-deb", keys, here::signed).is_some()
    }

    /// The whole way that ends in an install: the signature, a newer version, and the sum.
    fn installs(list: &[u8], keys: &[Key], mine: Version) -> bool {
        let (d, mut sent) = (tempfile::tempdir().unwrap(), vec![]);
        deb::send(&mut sent, list, &mut &DEB[..]).unwrap();
        deb::receive(&mut &sent[..], d.path(), keys, mine).is_ok()
    }

    /// 0.1.3 is the first version with the new key. All keys are made here.
    #[test]
    fn a_new_key_takes_over_and_the_old_one_brings_nothing_newer() {
        let ((old, old_public), (new, new_public), (stranger, _)) =
            (test_key(), test_key(), test_key());
        let released = |mine| trusted(&[(old_public.as_str(), None)], mine);
        let both = [
            (new_public.as_str(), None),
            (old_public.as_str(), Some("0.1.3")),
        ];
        let next = |mine| trusted(&both, mine);

        // Copies that are out there take the first version with the new key, signed with the old one, and only that way.
        for mine in [(0, 1, 1), (0, 1, 2)] {
            assert!(installs(&list(&old, "0.1.3"), &released(mine), mine));
            assert!(!reads(&list(&new, "0.1.3"), &released(mine)));
        }

        let mine = (0, 1, 3);
        let keys = next(mine);
        // It then reads the list it came from without a complaint, and has nothing to install.
        assert!(reads(&list(&old, "0.1.3"), &keys));
        assert!(!installs(&list(&old, "0.1.3"), &keys, mine));
        // The new key brings the next one. The old one doesn't, whatever the version.
        assert!(installs(&list(&new, "0.1.4"), &keys, mine));
        for v in ["0.1.4", "0.2.0", "9.0.0", "999999.0.0"] {
            assert!(!reads(&list(&old, v), &keys), "{v}");
            assert!(!installs(&list(&old, v), &keys, mine), "{v}");
        }
        // The same version again, an older one, and a key of somebody else.
        for v in ["0.1.3", "0.1.2"] {
            assert!(!installs(&list(&new, v), &keys, mine), "{v}");
            assert!(!installs(&list(&old, v), &keys, mine), "{v}");
        }
        for v in ["0.1.3", "0.1.4"] {
            assert!(!reads(&list(&stranger, v), &keys), "{v}");
        }
        // Another version under a signature that was right.
        for key in [&old, &new] {
            let text = String::from_utf8(list(key, "0.1.3")).unwrap();
            assert!(!reads(text.replace("0.1.3", "0.1.4").as_bytes(), &keys));
            assert!(!reads(text.replace("0.1.3", "0.1.2").as_bytes(), &keys));
        }

        // A later copy that still has the old key in it doesn't give it more room.
        let mine = (0, 1, 5);
        assert!(!reads(&list(&old, "0.1.4"), &next(mine)));
        assert!(!reads(&list(&old, "0.1.6"), &next(mine)));
        assert!(installs(&list(&new, "0.1.6"), &next(mine), mine));
    }

    #[test]
    fn a_mistake_in_the_version_of_the_old_key_gives_it_no_room() {
        let ((old, public), mine) = (test_key(), (0, 1, 3));
        let high = trusted(&[(public.as_str(), Some("9.9.9"))], mine);
        assert!(!reads(&list(&old, "0.1.4"), &high));
        assert!(reads(&list(&old, "0.1.3"), &high));
        let odd = trusted(&[(public.as_str(), Some("0.1"))], mine);
        assert!(!reads(&list(&old, "0.1.3"), &odd));
    }
}
