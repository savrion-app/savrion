//! Which version of Savrion kept this data last, and whether this one understands it. `apps/desktop` uses this file too.
//!
//! **Raise `FORMAT`** when an older Savrion would lose or break something in the files that a newer one wrote: another meaning,
//! or a new field in a file that is written as a whole. A new kind of line in a chat needs nothing: an older Savrion leaves it
//! alone. Old chat files are never rewritten. What has to change for a new number is done in `Engine::open`, before `keep`.
//! Before that, `backup.rs` copies the data next to it, because an older Savrion can't open it afterwards.

use serde_json::Value;
use std::path::{Path, PathBuf};

// Older engines discard scheduled drafts, pending cancellations and the send ID of a task (`Task::send`) on a list
// rewrite. All three came with 2, before 2 was released: data of format 1 simply lacks them.
pub const FORMAT: u64 = 2;

fn file(data: &Path) -> PathBuf {
    data.join("format.json")
}

fn checked(data: &Path, mine: u64, version: &str) -> Result<Option<Value>, String> {
    let bytes = match std::fs::read(file(data)) {
        Ok(bytes) => bytes,
        // The earliest versions didn't write a marker.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(format!(
                "Savrion couldn't read the version of your saved chats. {e}"
            ));
        }
    };
    let kept = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
    match kept["format"].as_u64() {
        None | Some(0) => {
            if ["list.jsonl", "chats", "aside"]
                .iter()
                .all(|name| matches!(data.join(name).try_exists(), Ok(false)))
            {
                return Ok(None);
            }
            return Err("Savrion couldn't check the version of your chats. The format.json file is damaged. Keep the data folder intact and restore that file from a matching backup.".into());
        }
        Some(n) if n <= mine => return Ok(Some(kept)),
        _ => {}
    }
    let by = kept["by"].as_str().unwrap_or("a newer version");
    Err(format!(
        "Your chats were last used by Savrion {by}, and this is the older version {version}. It doesn't understand everything \
         that the newer one keeps, so it doesn't open them. Nothing was changed.\n\nInstall the newer version again and all \
         your chats are there."
    ))
}

/// Check the saved data before opening it, without writing anything.
pub fn newer(data: &Path, mine: u64, version: &str) -> Option<String> {
    checked(data, mine, version).err()
}

/// The engine writes this when it left the format alone because it couldn't back up the data first (`backup.rs`). The
/// window shows what it says.
pub const WAITS: &str = "backup-needed.txt";

/// The engine writes this while it backs up the data, again well within every `BUSY_EVERY` (with how far it is, see
/// `busy_text`), and removes it after. Meanwhile the window waits for the outcome and shows how far it is, instead of
/// saying that the engine doesn't answer.
pub const BUSY: &str = "backing-up.txt";
#[allow(dead_code, reason = "only the window reads it")]
pub const BUSY_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the engine backs up the data now: it wrote `BUSY` a short while ago. One that stopped halfway leaves an old
/// file, and then this is false again.
#[allow(dead_code, reason = "only the window reads it")]
pub fn backing_up(data: &Path) -> bool {
    std::fs::metadata(data.join(BUSY))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age < BUSY_EVERY * 4)
}

/// What `BUSY` holds: when the backup began, then how far it is, as `<done> <of>`. Copying a file and saving it to disk
/// are one step each, so `of` is twice the number of files. `of` is 0 while the engine still counts them.
#[allow(dead_code, reason = "only the engine writes it")]
pub fn busy_text(began: &str, done: u64, of: u64) -> String {
    format!("{began}\n{done} {of}\n")
}

/// How far the backup that runs now is: (done, of). None while no backup runs or while it still counts the files.
#[allow(dead_code, reason = "only the window reads it")]
pub fn backup_progress(data: &Path) -> Option<(u64, u64)> {
    if !backing_up(data) {
        return None;
    }
    progress_of(&std::fs::read_to_string(data.join(BUSY)).ok()?)
}

#[allow(dead_code, reason = "only the window reads it")]
fn progress_of(text: &str) -> Option<(u64, u64)> {
    let (done, of) = text.lines().nth(1)?.trim().split_once(' ')?;
    let (done, of) = (done.parse::<u64>().ok()?, of.parse::<u64>().ok()?);
    (of > 0).then_some((done.min(of), of))
}

/// The format of the saved data, when this version would change it. Nothing saved yet: nothing to change.
#[allow(dead_code, reason = "the window only reads")]
pub fn older(data: &Path, mine: u64) -> Option<u64> {
    let kept = match checked(data, mine, "") {
        Ok(Some(kept)) => kept["format"].as_u64(),
        // The earliest versions didn't write a marker: that is number 1.
        Ok(None) => ["list.jsonl", "chats", "aside"]
            .iter()
            .any(|name| data.join(name).exists())
            .then_some(1),
        Err(_) => None,
    };
    kept.filter(|&n| n < mine)
}

/// Why the engine didn't change the format, if it said so after `since`.
#[allow(dead_code, reason = "only the window shows it")]
pub fn waits(data: &Path, since: std::time::SystemTime) -> Option<String> {
    let file = data.join(WAITS);
    let written = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
    (written >= since)
        .then(|| std::fs::read_to_string(&file).ok())
        .flatten()
        .filter(|text| !text.trim().is_empty())
}

/// From now on this data is ours.
#[allow(dead_code, reason = "the window only reads")]
pub fn keep(data: &Path, mine: u64, version: &str) -> std::io::Result<()> {
    let now = serde_json::json!({ "format": mine, "by": version });
    if checked(data, mine, version)
        .map_err(std::io::Error::other)?
        .as_ref()
        == Some(&now)
    {
        return Ok(());
    }
    computer::save(&file(data), now.to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_far_the_backup_is() {
        assert_eq!(
            progress_of(&busy_text("2026-12-21T10:00:00Z", 3, 10)),
            Some((3, 10))
        );
        assert_eq!(progress_of(&busy_text("x", 12, 10)), Some((10, 10)));
        // Still counting, written by an older engine, or broken.
        for text in [
            busy_text("x", 0, 0),
            "2026-12-21T10:00:00Z".into(),
            "x\n1\n".into(),
            "x\na b\n".into(),
            String::new(),
        ] {
            assert_eq!(progress_of(&text), None, "{text:?}");
        }
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(backup_progress(dir.path()), None);
        std::fs::write(dir.path().join(BUSY), busy_text("x", 5, 20)).unwrap();
        assert_eq!(backup_progress(dir.path()), Some((5, 20)));
    }

    #[test]
    fn a_missing_marker_still_allows_migration_but_read_errors_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        std::fs::write(data.join("list.jsonl"), "").unwrap();
        assert_eq!(newer(data, FORMAT, "candidate"), None, "legacy store");
        std::fs::create_dir(file(data)).unwrap();
        assert!(newer(data, FORMAT, "candidate").is_some());
        assert!(keep(data, FORMAT, "candidate").is_err());
        assert!(file(data).is_dir());
    }

    #[test]
    fn unknown_format_of_an_existing_store_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        std::fs::write(data.join("list.jsonl"), "").unwrap();
        for damaged in ["{", "{}", r#"{"format":"3"}"#, r#"{"format":0}"#] {
            std::fs::write(file(data), damaged).unwrap();
            assert!(newer(data, FORMAT, "candidate").is_some());
            assert!(keep(data, FORMAT, "candidate").is_err());
            assert_eq!(std::fs::read_to_string(file(data)).unwrap(), damaged);
        }
    }

    #[test]
    fn a_late_newer_marker_wins_before_saving() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        assert_eq!(newer(data, FORMAT, "candidate"), None);
        keep(data, FORMAT + 1, "future").unwrap();
        assert!(keep(data, FORMAT, "candidate").is_err());
        assert!(newer(data, FORMAT, "candidate").unwrap().contains("future"));
    }

    #[test]
    fn scheduled_drafts_require_a_newer_format_than_the_first_beta() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        keep(data, 1, "0.1.0").unwrap();
        assert_eq!(newer(data, FORMAT, "candidate"), None);
        keep(data, FORMAT, "candidate").unwrap();
        let before = std::fs::read(file(data)).unwrap();
        let warning = newer(data, 1, "0.1.0").expect("the old beta would discard scheduled drafts");
        assert!(warning.contains("candidate"));
        assert_eq!(std::fs::read(file(data)).unwrap(), before);
        assert_eq!(newer(data, FORMAT, "candidate"), None);
    }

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
