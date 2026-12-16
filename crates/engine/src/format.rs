//! Which version of Savrion kept this data last, and whether this one understands it. `apps/desktop` uses this file too.
//!
//! **Raise `FORMAT`** when an older Savrion would lose or break something in the files that a newer one wrote: another meaning,
//! or a new field in a file that is written as a whole. A new kind of line in a chat needs nothing: an older Savrion leaves it
//! alone. Old chat files are never rewritten. What has to change for a new number is done in `Engine::open`, before `keep`.

use serde_json::Value;
use std::path::{Path, PathBuf};

pub const FORMAT: u64 = 1;

fn file(data: &Path) -> PathBuf {
    data.join("format.json")
}

fn read(data: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(file(data)).ok()?).ok()
}

/// What to say to the user when a newer Savrion kept this data. None: this one can go on. Changes nothing.
pub fn newer(data: &Path, mine: u64, version: &str) -> Option<String> {
    let kept = read(data)?;
    if kept["format"].as_u64()? <= mine {
        return None;
    }
    let by = kept["by"].as_str().unwrap_or("a newer version");
    Some(format!(
        "Your chats were last used by Savrion {by}, and this is the older version {version}. It doesn't understand everything \
         that the newer one keeps, so it doesn't open them. Nothing was changed.\n\nInstall the newer version again and all \
         your chats are there."
    ))
}

/// From now on this data is ours.
#[allow(dead_code, reason = "the window only reads")]
pub fn keep(data: &Path, mine: u64, version: &str) -> std::io::Result<()> {
    let now = serde_json::json!({ "format": mine, "by": version });
    if read(data).as_ref() == Some(&now) {
        return Ok(());
    }
    computer::save(&file(data), now.to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_version_leaves_newer_data_alone_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        assert_eq!(
            newer(data, 1, "0.1.0"),
            None,
            "nothing is there yet, or it's from before this file"
        );
        keep(data, 1, "0.1.0").unwrap();
        assert_eq!(newer(data, 1, "0.1.0"), None);
        assert_eq!(
            newer(data, 2, "0.3.0"),
            None,
            "a newer one goes on with what is there"
        );
        keep(data, 2, "0.3.0").unwrap();
        let says = newer(data, 1, "0.1.0").unwrap();
        assert!(says.contains("0.3.0") && says.contains("0.1.0"), "{says}");
        // Nobody can read it after a power cut. That may never close the door to the chats.
        std::fs::write(file(data), "{\"form").unwrap();
        assert_eq!(newer(data, 1, "0.1.0"), None);
    }
}
