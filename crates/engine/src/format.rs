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

/// A second marker, written with the first. When `format.json` can't be read, this one says the format.
const COPY: &str = "format-copy.json";

/// The highest format that a version without [`COPY`] wrote. Without a copy, the data can't be newer than this.
const BEFORE_COPY: u64 = 2;

/// What the window shows when the marker is damaged and the data doesn't say for sure which format it has.
pub const DAMAGED: &str = "Savrion can't open your chats. The file format.json in its data folder is damaged, and \
    Savrion can't tell for sure which version saved the chats last. Nothing was changed.\n\nTo fix it, put back \
    format.json from a backup of the data folder. If no newer Savrion used these chats, you can also delete format.json \
    and format-copy.json: Savrion then backs up the chats before it opens them.";

/// Whether something in the data folder needs the marker: without it, there is nothing to keep yet.
fn has_data(data: &Path) -> bool {
    !["list.jsonl", "chats", "aside"]
        .iter()
        .all(|name| matches!(data.join(name).try_exists(), Ok(false)))
}

/// The marker, or None when it's missing. Err: there, but it can't be read as a marker at all (empty, zeros, cut off,
/// not JSON). A marker that is JSON with an unknown shape isn't counted as damaged here: something wrote it on purpose.
fn marker(file: &Path) -> Result<Option<Value>, std::io::Result<()>> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Err(e)),
    };
    serde_json::from_slice::<Value>(&bytes)
        .map(Some)
        .map_err(|_| Ok(()))
}

/// Of a row of `list.jsonl`: something that only format 2 writes. Format 1 lacks all of it (see `FORMAT`).
fn of_format_2(row: &Value) -> bool {
    let item = &row["task"];
    let (task, extra) = (&item["task"], &item["extra"]);
    let some = |v: &Value| v.as_array().is_some_and(|all| !all.is_empty());
    let scheduled = |queue: &Value| {
        queue
            .as_array()
            .is_some_and(|all| all.iter().any(|q| !q["schedule"].is_null()))
    };
    !row["placed"].is_null()
        || some(&item["scheduled"])
        || !task["send"].is_null()
        || !task["subagent_model"].is_null()
        || !extra["interrupted_chat"].is_null()
        || !extra["pending_handoff"].is_null()
        || some(&extra["removing"])
        || scheduled(&task["queue"])
        || extra["kept"]
            .as_array()
            .is_some_and(|all| all.iter().any(|k| scheduled(&k["queue"])))
}

/// Of a line that can't be read, such as one that a crash cut off: it names something that only format 2 writes. Text of
/// the user can't look like this, as its quotes have a backslash.
fn names_format_2(line: &[u8]) -> bool {
    let names: [&[u8]; 7] = [
        b"\"placed\":",
        b"\"scheduled\":",
        b"\"send\":",
        b"\"subagent_model\":",
        b"\"removing\":",
        b"\"interrupted_chat\":",
        b"\"pending_handoff\":",
    ];
    names
        .iter()
        .any(|name| line.windows(name.len()).any(|part| part == *name))
}

/// The format of the data when `format.json` is damaged: from [`COPY`], checked against what the list of tasks holds.
/// Err when they don't agree or can't be read: then nobody can say for sure, and nothing is guessed.
fn inferred(data: &Path) -> Result<Value, String> {
    let list = match std::fs::read(data.join("list.jsonl")) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(format!("the list of tasks can't be read: {e}")),
    };
    let second = list.split(|b| *b == b'\n').any(|line| {
        serde_json::from_slice::<Value>(line)
            .map_or_else(|_| names_format_2(line), |row| of_format_2(&row))
    });
    let from_list = if second { 2 } else { 1 };
    let how = if second {
        "the list of tasks holds what only format 2 writes"
    } else {
        "the list of tasks holds nothing that format 1 lacks"
    };
    let made = |n: u64, by: &Value, how: String| {
        let by = by.as_str().unwrap_or("an unknown version");
        Ok(serde_json::json!({ "format": n, "by": by, "inferred": how }))
    };
    match marker(&data.join(COPY)) {
        Ok(Some(copy)) => match copy["format"].as_u64() {
            Some(n) if n >= from_list => {
                made(n, &copy["by"], format!("{COPY} says {n}, and {how}"))
            }
            Some(n) => Err(format!("{COPY} says {n}, but {how}")),
            None => Err(format!("{COPY} is damaged too")),
        },
        // Only versions from before the copy kept this data.
        Ok(None) => made(
            from_list.min(BEFORE_COPY),
            &Value::Null,
            format!("there is no {COPY}, and {how}"),
        ),
        Err(Ok(())) => Err(format!("{COPY} is damaged too")),
        Err(Err(e)) => Err(format!("{COPY} can't be read: {e}")),
    }
}

fn checked(data: &Path, mine: u64, version: &str) -> Result<Option<Value>, String> {
    let copy = marker(&data.join(COPY));
    // A newer version writes the copy first, when it already changed the data. So a copy that this version doesn't
    // understand counts, whatever `format.json` says and also when that one is gone.
    if let Ok(Some(copy)) = &copy
        && copy["format"].as_u64().is_some_and(|n| n > mine)
    {
        return Err(too_new(copy, version));
    }
    let kept = match marker(&file(data)) {
        Ok(Some(kept)) => kept,
        Ok(None) => match copy {
            // The earliest versions didn't write a marker.
            Ok(None) => return Ok(None),
            _ if !has_data(data) => return Ok(None),
            // Only `format.json` got lost.
            Ok(Some(copy)) => copy,
            Err(_) => return Err(DAMAGED.into()),
        },
        Err(Err(e)) => {
            return Err(format!(
                "Savrion couldn't read the version of your saved chats. {e}"
            ));
        }
        Err(Ok(())) if !has_data(data) => return Ok(None),
        // Cut off or zeros, as after a power cut. The data itself says which format it has, if it says so clearly.
        Err(Ok(())) => inferred(data).map_err(|_| DAMAGED.to_owned())?,
    };
    match kept["format"].as_u64() {
        None | Some(0) => {
            if !has_data(data) {
                return Ok(None);
            }
            return Err(DAMAGED.into());
        }
        Some(n) if n <= mine => return Ok(Some(kept)),
        _ => {}
    }
    Err(too_new(&kept, version))
}

fn too_new(kept: &Value, version: &str) -> String {
    let by = kept["by"].as_str().unwrap_or("a newer version");
    format!(
        "Your chats were last used by Savrion {by}, and this is the older version {version}. It doesn't understand everything \
         that the newer one keeps, so it doesn't open them. Nothing was changed.\n\nInstall the newer version again and all \
         your chats are there."
    )
}

/// When `format.json` is damaged but the data says clearly which format it has: writes that format again, and says
/// what it did, for the log. Changes nothing otherwise. Only for the engine, while it holds its lock.
#[allow(dead_code, reason = "only the engine writes it")]
pub fn repair(data: &Path, mine: u64, version: &str) -> Result<Option<String>, String> {
    let kept = checked(data, mine, version)?;
    let Some(how) = kept.as_ref().and_then(|k| k["inferred"].as_str()) else {
        return Ok(None);
    };
    let n = kept
        .as_ref()
        .and_then(|k| k["format"].as_u64())
        .unwrap_or(1);
    let size = std::fs::metadata(file(data)).map_or(0, |m| m.len());
    let now = serde_json::json!({ "format": n, "by": version });
    computer::save(&file(data), now.to_string().as_bytes()).map_err(|e| e.to_string())?;
    Ok(Some(format!(
        "format.json was damaged ({size} bytes). Wrote format {n} again, because {how}."
    )))
}

/// Whether this is the message about a damaged marker, for the window's "Open data folder".
#[allow(dead_code, reason = "only the window asks")]
pub fn is_damaged(text: &str) -> bool {
    text == DAMAGED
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

/// From now on this data is ours. The copy goes first: a crash in between leaves a readable `format.json` as it was.
#[allow(dead_code, reason = "the window only reads")]
pub fn keep(data: &Path, mine: u64, version: &str) -> std::io::Result<()> {
    let now = serde_json::json!({ "format": mine, "by": version });
    checked(data, mine, version).map_err(std::io::Error::other)?;
    for name in [COPY, "format.json"] {
        if !matches!(marker(&data.join(name)), Ok(Some(kept)) if kept == now) {
            computer::save(&data.join(name), now.to_string().as_bytes())?;
        }
    }
    Ok(())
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
        // JSON, but not a marker: something wrote it on purpose. A cut-off marker is in the tests below.
        for damaged in ["{}", r#"{"format":"3"}"#, r#"{"format":0}"#, "1", "1.0"] {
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
        // Nobody can read it after a power cut. The copy still says that a newer version was here.
        std::fs::write(file(data), "{\"form").unwrap();
        assert!(newer(data, 1, "0.1.0").unwrap().contains("0.3.0"));
        // Both gone, and there are no chats to lose: that may never close the door.
        std::fs::write(data.join(COPY), "{\"form").unwrap();
        assert_eq!(newer(data, 1, "0.1.0"), None);
    }

    /// A row of `list.jsonl` as format 1 writes it.
    const ROW_1: &str = r#"{"v":1,"task":{"task":{"id":"t1","queue":[{"id":"q","text":"hi"}]},"extra":{"turn":1}}}"#;

    /// Empty, zeros, cut off, a BOM, bytes that aren't text: what a power cut or a damaged disk leaves.
    const BROKEN: [&[u8]; 5] = [
        b"",
        &[0; 64],
        b"{\"form",
        b"\xEF\xBB\xBF{\"format\":1}",
        b"\xFF\xFE\x00",
    ];

    fn with_list(rows: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut list = rows.join("\n");
        list.push('\n');
        std::fs::write(dir.path().join("list.jsonl"), list).unwrap();
        dir
    }

    #[test]
    fn a_damaged_marker_of_the_first_beta_is_written_again() {
        for broken in BROKEN {
            // A torn last line, as a crash leaves it, says nothing either way.
            let dir = with_list(&[ROW_1, r#"{"v":1,"task":{"task":{"id":"t2","se"#]);
            let data = dir.path();
            std::fs::write(file(data), broken).unwrap();
            assert_eq!(newer(data, FORMAT, "candidate"), None, "{broken:?}");
            assert_eq!(older(data, FORMAT), Some(1), "it gets a backup first");
            let said = repair(data, FORMAT, "candidate").unwrap().unwrap();
            assert!(
                said.contains("format 1") && said.contains("nothing that format 1 lacks"),
                "{said}"
            );
            assert_eq!(
                std::fs::read_to_string(file(data)).unwrap(),
                r#"{"by":"candidate","format":1}"#
            );
            assert_eq!(
                newer(data, 1, "0.1.0"),
                None,
                "the first beta opens it again"
            );
            assert_eq!(repair(data, FORMAT, "candidate"), Ok(None), "once");
        }
    }

    #[test]
    fn a_damaged_marker_of_format_2_data_is_written_again() {
        let task = |task: &str, extra: &str, more: &str| {
            format!(
                r#"{{"v":1,"task":{{"task":{{"id":"t9"{task}}},"extra":{{"turn":1{extra}}}{more}}}}}"#
            )
        };
        let second = [
            task(r#","send":"s1""#, "", ""),
            task("", "", r#","scheduled":[{"id":"q","schedule":{"at":1}}]"#),
            task("", r#","removing":["q"]"#, ""),
            task("", r#","interrupted_chat":"c1""#, ""),
            task("", r#","pending_handoff":{"seq":3}"#, ""),
            task(r#","subagent_model":"small""#, "", ""),
            r#"{"v":1,"placed":{"task":{"id":"t9","from":"release"},"extra":{"turn":1}}}"#
                .to_owned(),
            // Cut off by the same power cut.
            r#"{"v":1,"task":{"task":{"id":"t9","send":"s1","que"#.to_owned(),
            task(r#","queue":[{"id":"q","schedule":{"at":1}}]"#, "", ""),
            task(
                "",
                r#","kept":[{"queue":[{"id":"q","schedule":{"at":1}}]}]"#,
                "",
            ),
        ];
        for row in &second {
            let dir = with_list(&[ROW_1, row]);
            let data = dir.path();
            std::fs::write(file(data), [0u8; 8]).unwrap();
            assert_eq!(older(data, FORMAT), None, "{row}: no change, no backup");
            let said = repair(data, FORMAT, "candidate").unwrap().unwrap();
            assert!(said.contains("format 2"), "{row}: {said}");
            assert!(
                newer(data, 1, "0.1.0").is_some(),
                "{row}: the first beta keeps its hands off"
            );
        }
        // What the user wrote isn't a name of a field, also in a line that is cut off.
        let dir = with_list(&[r#"{"v":1,"task":{"task":{"id":"t9","title":"say \"send\": x"#]);
        std::fs::write(file(dir.path()), "").unwrap();
        assert_eq!(older(dir.path(), FORMAT), Some(1));
        // Empty values are what format 1 leaves out too.
        let dir = with_list(&[&task(
            r#","send":null"#,
            r#","removing":[]"#,
            r#","scheduled":[]"#,
        )]);
        std::fs::write(file(dir.path()), "").unwrap();
        assert_eq!(older(dir.path(), FORMAT), Some(1));
    }

    #[test]
    fn the_copy_says_which_format_when_the_marker_is_damaged() {
        let dir = with_list(&[ROW_1]);
        let data = dir.path();
        keep(data, FORMAT, "candidate").unwrap();
        assert_eq!(
            std::fs::read(data.join(COPY)).unwrap(),
            std::fs::read(file(data)).unwrap()
        );
        std::fs::write(file(data), "").unwrap();
        // The list alone would say 1.
        assert_eq!(older(data, FORMAT), None);
        assert!(
            repair(data, FORMAT, "candidate")
                .unwrap()
                .unwrap()
                .contains("format 2")
        );
        // A newer version's copy: this one says so and changes nothing.
        keep(data, FORMAT + 1, "future").unwrap();
        std::fs::write(file(data), [0u8; 4]).unwrap();
        let says = newer(data, FORMAT, "candidate").unwrap();
        assert!(says.contains("future"), "{says}");
        assert!(repair(data, FORMAT, "candidate").is_err());
        assert!(keep(data, FORMAT, "candidate").is_err());
        assert_eq!(std::fs::read(file(data)).unwrap(), [0u8; 4]);
    }

    /// A newer version stopped between writing the copy and `format.json`, or `format.json` got lost: the data can be of
    /// the newer format already. This version keeps its hands off, and never writes its own number over it.
    #[test]
    fn a_newer_copy_counts_whatever_the_marker_says() {
        let markers: [Option<&[u8]>; 4] = [
            Some(br#"{"format":2,"by":"candidate"}"#),
            Some(br#"{"format":1,"by":"0.1.0"}"#),
            Some(b""),
            None,
        ];
        for before in markers {
            let dir = with_list(&[ROW_1]);
            let data = dir.path();
            let newer_copy = r#"{"format":3,"by":"future"}"#;
            std::fs::write(data.join(COPY), newer_copy).unwrap();
            if let Some(before) = before {
                std::fs::write(file(data), before).unwrap();
            }
            assert!(newer(data, FORMAT, "candidate").unwrap().contains("future"));
            assert_eq!(older(data, FORMAT), None, "no backup and no change");
            assert!(repair(data, FORMAT, "candidate").is_err());
            assert!(keep(data, FORMAT, "candidate").is_err());
            assert_eq!(std::fs::read(file(data)).ok().as_deref(), before);
            assert_eq!(
                std::fs::read_to_string(data.join(COPY)).unwrap(),
                newer_copy
            );
        }
    }

    #[test]
    fn a_lost_marker_is_what_the_copy_says() {
        let dir = with_list(&[ROW_1]);
        let data = dir.path();
        keep(data, FORMAT, "candidate").unwrap();
        std::fs::remove_file(file(data)).unwrap();
        assert_eq!(newer(data, FORMAT, "candidate"), None);
        assert_eq!(
            older(data, FORMAT),
            None,
            "format 2 data isn't taken for format 1"
        );
        assert_eq!(repair(data, FORMAT, "candidate"), Ok(None));
        keep(data, FORMAT, "candidate").unwrap();
        assert!(newer(data, 1, "0.1.0").is_some());
        // With a damaged copy nobody can say.
        std::fs::remove_file(file(data)).unwrap();
        std::fs::write(data.join(COPY), [0u8; 8]).unwrap();
        assert!(is_damaged(&newer(data, FORMAT, "candidate").unwrap()));
        // Deleting both, as the message says, opens the chats after a backup.
        std::fs::remove_file(data.join(COPY)).unwrap();
        assert_eq!(older(data, FORMAT), Some(1));
    }

    #[test]
    fn nothing_is_guessed_when_the_data_does_not_say_for_sure() {
        let second = r#"{"v":1,"task":{"task":{"id":"t9","send":"s1"},"extra":{}}}"#;
        // Damaged too; can't be read; says 1 while the list holds what only 2 writes.
        let copies: [&dyn Fn(&Path); 3] = [
            &|data| std::fs::write(data.join(COPY), [0u8; 16]).unwrap(),
            &|data| std::fs::create_dir(data.join(COPY)).unwrap(),
            &|data| std::fs::write(data.join(COPY), r#"{"format":1,"by":"0.1.0"}"#).unwrap(),
        ];
        for copy in copies {
            let dir = with_list(&[ROW_1, second]);
            let data = dir.path();
            std::fs::write(file(data), "").unwrap();
            copy(data);
            let says = newer(data, FORMAT, "candidate").unwrap();
            assert!(is_damaged(&says), "{says}");
            assert!(repair(data, FORMAT, "candidate").is_err());
            assert!(keep(data, FORMAT, "candidate").is_err());
            assert_eq!(std::fs::read(file(data)).unwrap(), b"");
        }
        // The list itself can't be read.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("list.jsonl")).unwrap();
        std::fs::write(file(dir.path()), "").unwrap();
        assert!(is_damaged(&newer(dir.path(), FORMAT, "candidate").unwrap()));
        // Without saved chats a damaged marker is no reason to stop.
        let empty = tempfile::tempdir().unwrap();
        std::fs::write(file(empty.path()), "").unwrap();
        assert_eq!(newer(empty.path(), FORMAT, "candidate"), None);
        assert_eq!(repair(empty.path(), FORMAT, "candidate"), Ok(None));
    }
}
