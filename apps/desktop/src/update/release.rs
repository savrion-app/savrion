//! What a release says about itself: one small file, with the signature on its first line and the rest as JSON. The signature is
//! over all of the rest, so the version, what is new and the sum of the setup program can't be changed by anyone else.

use serde::Deserialize;

pub type Version = (u32, u32, u32);

/// `1.2.3` and nothing else.
pub fn version(text: &str) -> Option<Version> {
    let mut n = text.split('.').map(|p| {
        let plain = !p.is_empty() && p.len() < 7 && p.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| p.parse().ok()).flatten()
    });
    let all = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(all)
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Release {
    /// `savrion ` and the platform, such as `savrion windows-x64`, so that a list for another program or system with the
    /// same key is no use here.
    what: String,
    pub version: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// What is new, in plain words, a line for each.
    #[serde(default)]
    pub news: Vec<String>,
}

/// The public half of a key that may sign.
#[derive(Clone, Debug)]
pub struct Key {
    pub public: String,
    /// The last version that this key may sign: another key took over from it. None: it signs every new version.
    pub last: Option<Version>,
}

impl Key {
    pub fn new(public: impl Into<String>) -> Key {
        Key {
            public: public.into(),
            last: None,
        }
    }
}

#[cfg(test)]
pub const WHAT: &str = "savrion windows-x64";

/// Every platform with a list of its own, `<platform>.txt`, and how its file ends.
pub const PLATFORMS: [(&str, &str); 6] = [
    ("windows-x64", ".exe"),
    ("macos-arm64", ".tar.gz"),
    ("macos-x64", ".tar.gz"),
    ("linux-x64", ".tar.gz"),
    ("linux-x64-appimage", ".AppImage"),
    ("linux-x64-deb", ".deb"),
];

/// None: it isn't signed by one of these keys, that key may not sign this version anymore, or it isn't a release for this
/// platform. `signed(key, message, signature)`.
pub fn read(
    text: &[u8],
    platform: &str,
    keys: &[Key],
    signed: impl Fn(&str, &[u8], &str) -> bool,
) -> Option<Release> {
    let end = text.iter().position(|b| *b == b'\n')?;
    let signature = std::str::from_utf8(&text[..end]).ok()?.trim();
    let rest = &text[end + 1..];
    // Nothing of it is read before this.
    let key = keys.iter().find(|k| signed(&k.public, rest, signature))?;
    let r: Release = serde_json::from_slice(rest).ok()?;
    let name = r
        .file
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let ending = PLATFORMS.iter().find(|(p, _)| *p == platform)?.1;
    let good = r.what.strip_prefix("savrion ") == Some(platform)
        && version(&r.version).is_some_and(|v| key.last.is_none_or(|last| v <= last))
        && name
        && r.file.ends_with(ending)
        && r.file.len() > ending.len()
        && r.sha256.len() == 64;
    good.then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{"what":"savrion windows-x64","version":"0.2.0","file":"Savrion-0.2.0-setup.exe","size":5,"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","news":["Faster"]}"#;

    #[test]
    fn versions_are_three_numbers() {
        assert_eq!(version("0.10.2"), Some((0, 10, 2)));
        assert!(version("0.10.0") > version("0.9.9"));
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "v1.2.3",
            "1.2.-3",
            "1.2.3-beta",
            "1..3",
            "9999999.0.0",
        ] {
            assert_eq!(version(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_signed_list_for_this_program_counts() {
        let keys = [Key::new("key")];
        let all = |json: &str| format!("sig\n{json}");
        let yes = |k: &str, m: &[u8], s: &str| k == "key" && s == "sig" && m.starts_with(b"{");
        let w = "windows-x64";
        assert_eq!(
            read(all(LIST).as_bytes(), w, &keys, yes).unwrap().news,
            ["Faster"]
        );
        assert_eq!(read(all(LIST).as_bytes(), w, &keys, |_, _, _| false), None);
        assert_eq!(
            read(all(LIST).as_bytes(), w, &[], yes),
            None,
            "without a key nothing is trusted"
        );
        assert_eq!(
            read(LIST.as_bytes(), w, &keys, yes),
            None,
            "no signature at all"
        );
        assert_eq!(
            read(all(LIST).as_bytes(), "macos-arm64", &keys, yes),
            None,
            "another system"
        );
        for (from, to) in [
            ("savrion windows-x64", "another program"),
            ("0.2.0\"", "newest\""),
            ("Savrion-0.2.0-setup.exe", "../../setup.exe"),
            ("Savrion-0.2.0-setup.exe", "setup.bat"),
            ("aaaa", "a"),
            ("\"size\":5,", ""),
        ] {
            let other = LIST.replacen(from, to, 1);
            assert!(
                other != LIST && read(all(&other).as_bytes(), w, &keys, yes).is_none(),
                "{to}"
            );
        }
    }

    #[test]
    fn each_system_takes_only_its_own_list_and_file() {
        let keys = [Key::new("key")];
        let yes = |_: &str, _: &[u8], s: &str| s == "sig";
        let list = |platform: &str, file: &str| {
            format!(
                r#"sig
{{"what":"savrion {platform}","version":"0.2.0","file":"{file}","size":5,"sha256":"{}","news":["Faster"]}}"#,
                "a".repeat(64)
            )
        };
        for (platform, file) in [
            ("macos-arm64", "Savrion-macos-arm64.tar.gz"),
            ("macos-x64", "Savrion-macos-x64.tar.gz"),
            ("linux-x64", "Savrion-linux-x64.tar.gz"),
            ("linux-x64-appimage", "Savrion-linux-x64.AppImage"),
            ("linux-x64-deb", "Savrion-linux-x64.deb"),
        ] {
            let text = list(platform, file);
            assert_eq!(
                read(text.as_bytes(), platform, &keys, yes).unwrap().file,
                file
            );
            for other in PLATFORMS.iter().map(|p| p.0).filter(|p| *p != platform) {
                assert!(
                    read(text.as_bytes(), other, &keys, yes).is_none(),
                    "{platform} as {other}"
                );
            }
            assert!(read(list(platform, "x.exe").as_bytes(), platform, &keys, yes).is_none());
            assert!(
                read(
                    list(platform, "../a.tar.gz").as_bytes(),
                    platform,
                    &keys,
                    yes
                )
                .is_none()
            );
        }
        assert!(
            read(
                list("linux-x64", ".tar.gz").as_bytes(),
                "linux-x64",
                &keys,
                yes
            )
            .is_none()
        );
        assert!(
            read(
                list("solaris", "a.tar.gz").as_bytes(),
                "solaris",
                &keys,
                yes
            )
            .is_none()
        );
    }
}
