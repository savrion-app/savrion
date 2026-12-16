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
    /// Always `savrion windows-x64`, so that a list for another program or system with the same key is no use here.
    what: String,
    pub version: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// What is new, in plain words, a line for each.
    #[serde(default)]
    pub news: Vec<String>,
}

pub const WHAT: &str = "savrion windows-x64";

/// None: it isn't signed by one of these keys, or it isn't a release for here. `signed(key, message, signature)`.
pub fn read(
    text: &[u8],
    keys: &[String],
    signed: impl Fn(&str, &[u8], &str) -> bool,
) -> Option<Release> {
    let end = text.iter().position(|b| *b == b'\n')?;
    let signature = std::str::from_utf8(&text[..end]).ok()?.trim();
    let rest = &text[end + 1..];
    // Nothing of it is read before this.
    if !keys.iter().any(|k| signed(k, rest, signature)) {
        return None;
    }
    let r: Release = serde_json::from_slice(rest).ok()?;
    let name = r
        .file
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let good = r.what == WHAT
        && version(&r.version).is_some()
        && name
        && r.file.ends_with(".exe")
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
        let keys = ["key".to_owned()];
        let all = |json: &str| format!("sig\n{json}");
        let yes = |k: &str, m: &[u8], s: &str| k == "key" && s == "sig" && m.starts_with(b"{");
        assert_eq!(
            read(all(LIST).as_bytes(), &keys, yes).unwrap().news,
            ["Faster"]
        );
        assert_eq!(read(all(LIST).as_bytes(), &keys, |_, _, _| false), None);
        assert_eq!(
            read(all(LIST).as_bytes(), &[], yes),
            None,
            "without a key nothing is trusted"
        );
        assert_eq!(
            read(LIST.as_bytes(), &keys, yes),
            None,
            "no signature at all"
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
                other != LIST && read(all(&other).as_bytes(), &keys, yes).is_none(),
                "{to}"
            );
        }
    }
}
