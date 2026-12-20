//! A copy of the saved chats before this version changes how they're kept (`format.rs`). After the change an older Savrion
//! can't open them, so this copy is the way back.
//!
//! - **Where:** a folder next to the data folder, `<name>-backup-<date>` (UTC), so that restoring it is a rename. See
//!   `docs/guide/what-changed.md`.
//! - **At once:** it's made as `<name>-backup-<date>.partial` and only gets its name when every file is on disk. What a
//!   crash leaves behind is removed the next time.
//! - **Left out:** what is big or made again (copies of projects, Git snapshots, browser data, downloads, what was moved
//!   aside) and what is only there while Savrion runs. These stay in the data folder; the guide says to move them back.
//! - **Too little room, or the copy fails:** the format stays as it is and the engine doesn't start. It says why in
//!   `format::WAITS`, which the window shows, and in `engine.log`. The version from before can still open the data, and
//!   the next start tries again. There is no read-only mode to fall back on.
//! - **Once:** no new backup while the newest one is of the same data for the same change. The two newest stay.

use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Not copied: big or made again, or only there while Savrion runs.
const LEFT_OUT: [&str; 16] = [
    "copies",
    "snaps",
    "mirrors",
    "aside",
    "trash",
    "webview",
    "browser",
    "update",
    "lock",
    "engine.lock",
    "window.lock",
    "engine.address",
    "engine.sock",
    "engine.log",
    ABOUT,
    crate::format::WAITS,
];

/// In each backup: what it is, and of which data.
const ABOUT: &str = "backup.json";
const KEEP: usize = 2;
/// Room that stays free after the copy, so Savrion can go on writing.
const SPARE: u64 = 100 << 20;
const PARTIAL: &str = ".partial";

#[derive(Debug)]
pub enum Done {
    Made { at: PathBuf, files: u64, bytes: u64 },
    Had(PathBuf),
}

#[derive(Debug)]
pub enum Failed {
    Room { need: u64, free: u64 },
    Copy(String),
}

impl Failed {
    fn text(&self) -> String {
        let start = "Savrion backs up your chats before it changes how they're saved, so that the version you used before \
                     can still open the copy.";
        let end = "Nothing was changed, and the version you used before can still open your chats.";
        match self {
            Failed::Room { need, free } => format!(
                "{start} There isn't enough free space on the disk for that: it needs {} and {} is free. {end} Free up some \
                 space, then open Savrion again.",
                size(*need),
                size(*free)
            ),
            Failed::Copy(why) => format!(
                "{start} That backup didn't work. {end} Open Savrion again to try once more.\n\n{why}"
            ),
        }
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b => format!("{} MB", b.div_ceil(1 << 20)),
    }
}

/// Before anything can change the format: a backup, or the reason why the engine stops here.
pub fn before_change(data: &Path, to: u64, by: &str) -> Result<(), String> {
    guard(data, to, by, &crate::time::now(), free, None)
}

fn guard(
    data: &Path,
    to: u64,
    by: &str,
    now: &str,
    room: fn(&Path) -> Option<u64>,
    stop_after: Option<u64>,
) -> Result<(), String> {
    let waits = data.join(crate::format::WAITS);
    let Some(from) = crate::format::older(data, to) else {
        let _ = fs::remove_file(&waits);
        return Ok(());
    };
    let began = Instant::now();
    match make(data, from, to, by, now, room, stop_after) {
        Ok(done) => {
            let what = match done {
                Done::Made { at, files, bytes } => format!(
                    "Backed up {files} files ({}) to {} in {:.1} s, before changing the data format from {from} to {to}.",
                    size(bytes),
                    at.display(),
                    began.elapsed().as_secs_f64()
                ),
                Done::Had(at) => format!(
                    "{} already holds this data from before format {to}. No new backup.",
                    at.display()
                ),
            };
            log(data, &what);
            let _ = fs::remove_file(&waits);
            Ok(())
        }
        Err(failed) => {
            let text = failed.text();
            let _ = fs::write(&waits, &text);
            Err(text)
        }
    }
}

fn log(data: &Path, text: &str) {
    let file = fs::File::options()
        .create(true)
        .append(true)
        .open(data.join("engine.log"));
    let _ = file.and_then(|mut f| writeln!(f, "{} {text}", crate::time::now()));
}

/// `2026-12-20T15:30:00.123Z` → `2026-12-20-153000`.
fn stamp(now: &str) -> String {
    let (day, rest) = now.split_once('T').unwrap_or((now, ""));
    let clock: String = rest.chars().take(8).filter(char::is_ascii_digit).collect();
    format!("{day}-{clock}")
}

/// The part after `<name>-backup-` of a folder that is ours: `YYYY-MM-DD-HHMMSS`, maybe with `-N`.
fn ours(rest: &str) -> bool {
    let (base, extra) = match rest.get(17..) {
        Some(extra) => (&rest[..17], extra),
        None => return false,
    };
    let shape = base.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 | 10 => b == b'-',
        _ => b.is_ascii_digit(),
    });
    let extra_ok = extra.is_empty()
        || extra
            .strip_prefix('-')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    shape && extra_ok
}

/// Backups and leftovers of this data folder in the folder around it: (complete ones oldest first, partial ones).
fn backups(parent: &Path, prefix: &str) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut whole, mut partial) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(prefix) else {
            continue;
        };
        // Only real folders: never through a link.
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        match rest.strip_suffix(PARTIAL) {
            Some(rest) if ours(rest) => partial.push(entry.path()),
            None if ours(rest) && entry.path().join(ABOUT).is_file() => whole.push(entry.path()),
            _ => {}
        }
    }
    whole.sort();
    (whole, partial)
}

/// What says whether the data changed since a backup: the format marker and the list of tasks.
fn state(data: &Path) -> Value {
    let marker = fs::read_to_string(data.join("format.json")).ok();
    let list = fs::metadata(data.join("list.jsonl")).ok().map(|m| {
        let at = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        json!([m.len(), at])
    });
    json!({ "marker": marker, "list": list })
}

fn walk(
    from: &Path,
    top: bool,
    each: &mut dyn FnMut(&Path, &fs::Metadata) -> Result<(), String>,
) -> Result<(), String> {
    let entries = fs::read_dir(from).map_err(|e| format!("Can't read {}: {e}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Can't read {}: {e}", from.display()))?;
        let name = entry.file_name();
        if top && LEFT_OUT.iter().any(|n| name == *n) {
            continue;
        }
        let path = entry.path();
        // Links aren't followed: they can lead out of the data folder.
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("Can't read {}: {e}", path.display()))?;
        if meta.is_symlink() {
            continue;
        }
        each(&path, &meta)?;
        if meta.is_dir() {
            walk(&path, false, each)?;
        }
    }
    Ok(())
}

fn make(
    data: &Path,
    from: u64,
    to: u64,
    by: &str,
    now: &str,
    room: fn(&Path) -> Option<u64>,
    stop_after: Option<u64>,
) -> Result<Done, Failed> {
    let (Some(parent), Some(name)) = (data.parent(), data.file_name()) else {
        return Err(Failed::Copy(format!(
            "{} has no folder around it for a backup.",
            data.display()
        )));
    };
    let prefix = format!("{}-backup-", name.to_string_lossy());
    let (whole, partial) = backups(parent, &prefix);
    // Left by a copy that was cut off.
    for half in partial {
        let _ = fs::remove_dir_all(half);
    }
    let now_state = state(data);
    if let Some(last) = whole.last() {
        let about = fs::read(last.join(ABOUT)).ok();
        let about: Value = about
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if about["from"] == from && about["to"] == to && about["state"] == now_state {
            return Ok(Done::Had(last.clone()));
        }
    }

    let mut bytes = 0;
    walk(data, true, &mut |_, meta| {
        bytes += if meta.is_file() { meta.len() } else { 0 };
        Ok(())
    })
    .map_err(Failed::Copy)?;
    let need = bytes + SPARE;
    if let Some(free) = room(parent)
        && free < need
    {
        return Err(Failed::Room { need, free });
    }

    let base = format!("{prefix}{}", stamp(now));
    let mut final_name = base.clone();
    let mut n = 1;
    while parent.join(&final_name).exists()
        || parent.join(format!("{final_name}{PARTIAL}")).exists()
    {
        n += 1;
        final_name = format!("{base}-{n}");
    }
    let target = parent.join(&final_name);
    let temp = parent.join(format!("{final_name}{PARTIAL}"));
    let copied = (|| {
        private_dir(&temp).map_err(|e| format!("Can't make {}: {e}", temp.display()))?;
        let mut files = 0u64;
        walk(data, true, &mut |path, meta| {
            let rel = path.strip_prefix(data).map_err(|e| e.to_string())?;
            let into = temp.join(rel);
            if meta.is_dir() {
                return fs::create_dir(&into)
                    .map_err(|e| format!("Can't make {}: {e}", into.display()));
            }
            if stop_after.is_some_and(|most| files >= most) {
                return Err("The copy was cut off.".into());
            }
            copy_file(path, &into).map_err(|e| format!("Can't copy {}: {e}", path.display()))?;
            files += 1;
            Ok(())
        })?;
        let about = json!({ "from": from, "to": to, "by": by, "made": now, "files": files, "bytes": bytes, "state": now_state });
        computer::save(&temp.join(ABOUT), about.to_string().as_bytes())
            .map_err(|e| format!("Can't save {}: {e}", temp.join(ABOUT).display()))?;
        computer::rename(&temp, &target)
            .map_err(|e| format!("Can't name {}: {e}", target.display()))?;
        Ok::<_, String>(files)
    })();
    let files = match copied {
        Ok(files) => files,
        Err(why) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(Failed::Copy(why));
        }
    };

    // Only after the new one is complete.
    let (whole, _) = backups(parent, &prefix);
    for old in whole.iter().rev().skip(KEEP) {
        let _ = fs::remove_dir_all(old);
    }
    Ok(Done::Made {
        at: target,
        files,
        bytes,
    })
}

/// Only the content, and on disk before the folder gets its name.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = fs::File::open(from)?;
    let mut copy = fs::File::create_new(to)?;
    std::io::copy(&mut source, &mut copy)?;
    copy.sync_all()
}

fn private_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(dir)
    }
    #[cfg(not(unix))]
    fs::create_dir(dir)
}

/// Free room on the disk of this folder. None: it can't be said, and then the copy itself finds out.
#[cfg(windows)]
fn free(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: the name ends with a zero, and there is one place to write to. The other two may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            name.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast, reason = "the types differ between systems")]
fn free(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: the name ends with a zero, and the structure is ours to fill.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(name.as_ptr(), &mut s) == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{self, FORMAT};

    fn plenty(_: &Path) -> Option<u64> {
        Some(u64::MAX)
    }

    fn little(_: &Path) -> Option<u64> {
        Some(1 << 20)
    }

    /// Data of the first beta in `<temp>/Savrion`.
    fn first_beta() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Savrion");
        fs::create_dir_all(data.join("chats")).unwrap();
        fs::write(data.join("list.jsonl"), "{\"v\":1,\"task\":\"T1\"}\n").unwrap();
        fs::write(data.join("chats").join("C1.jsonl"), "{\"seq\":1}\n").unwrap();
        fs::create_dir_all(data.join("tasks")).unwrap();
        fs::write(data.join("tasks").join("T1.json"), "{}").unwrap();
        format::keep(&data, 1, "0.1.0").unwrap();
        // Left out: a copy of a project, browser data, what only runs while Savrion runs.
        fs::create_dir_all(data.join("copies").join("T1")).unwrap();
        fs::write(
            data.join("copies").join("T1").join("big.bin"),
            vec![0u8; 4096],
        )
        .unwrap();
        fs::create_dir_all(data.join("webview")).unwrap();
        fs::write(data.join("webview").join("cache"), "x").unwrap();
        fs::write(data.join("engine.log"), "old log\n").unwrap();
        (dir, data)
    }

    fn whole(data: &Path) -> Vec<PathBuf> {
        backups(data.parent().unwrap(), "Savrion-backup-").0
    }

    fn partial(data: &Path) -> Vec<PathBuf> {
        backups(data.parent().unwrap(), "Savrion-backup-").1
    }

    const AT: &str = "2026-12-20T15:30:00.123Z";

    #[test]
    fn a_backup_is_made_before_the_change_and_not_twice() {
        let (_dir, data) = first_beta();
        guard(&data, FORMAT, "candidate", AT, plenty, None).unwrap();
        let made = whole(&data);
        assert_eq!(made.len(), 1);
        let b = &made[0];
        assert!(
            b.ends_with("Savrion-backup-2026-12-20-153000"),
            "{}",
            b.display()
        );
        assert_eq!(
            fs::read(b.join("list.jsonl")).unwrap(),
            fs::read(data.join("list.jsonl")).unwrap()
        );
        assert_eq!(
            fs::read(b.join("chats/C1.jsonl")).unwrap(),
            b"{\"seq\":1}\n"
        );
        assert!(b.join("tasks/T1.json").is_file());
        assert_eq!(format::older(b, FORMAT), Some(1));
        for out in ["copies", "webview", "engine.log"] {
            assert!(!b.join(out).exists(), "{out} is left out");
        }
        let about: Value = serde_json::from_slice(&fs::read(b.join(ABOUT)).unwrap()).unwrap();
        assert_eq!(
            (about["from"].as_u64(), about["to"].as_u64()),
            (Some(1), Some(FORMAT))
        );
        let log = fs::read_to_string(data.join("engine.log")).unwrap();
        assert!(log.contains("Backed up 4 files"), "{log}");

        // A start that stopped before the change: the same data, so no second copy.
        guard(
            &data,
            FORMAT,
            "candidate",
            "2026-12-20T15:31:00.000Z",
            plenty,
            None,
        )
        .unwrap();
        assert_eq!(whole(&data), made);
        assert!(
            fs::read_to_string(data.join("engine.log"))
                .unwrap()
                .contains("No new backup")
        );

        // After the change, nothing more.
        format::keep(&data, FORMAT, "candidate").unwrap();
        guard(
            &data,
            FORMAT,
            "candidate",
            "2026-12-20T15:32:00.000Z",
            plenty,
            None,
        )
        .unwrap();
        assert_eq!(whole(&data), made);
    }

    #[test]
    fn the_two_newest_backups_stay() {
        let (_dir, data) = first_beta();
        for (i, at) in [
            "2026-12-20T10:00:00.000Z",
            "2026-12-20T11:00:00.000Z",
            "2026-12-20T12:00:00.000Z",
        ]
        .into_iter()
        .enumerate()
        {
            // The older version ran in between and wrote to the list.
            fs::write(data.join("list.jsonl"), "x".repeat(i + 1)).unwrap();
            guard(&data, FORMAT, "candidate", at, plenty, None).unwrap();
        }
        let left: Vec<_> = whole(&data)
            .iter()
            .map(|p| p.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(
            left,
            [
                "Savrion-backup-2026-12-20-110000",
                "Savrion-backup-2026-12-20-120000"
            ]
        );
        // Unrelated folders next to the data are left alone.
        let parent = data.parent().unwrap();
        fs::create_dir(parent.join("Savrion-backup-mine")).unwrap();
        fs::create_dir(parent.join("Savrion-backup-2026-01-01-000000.partial-not")).unwrap();
        fs::write(data.join("list.jsonl"), "changed").unwrap();
        guard(
            &data,
            FORMAT,
            "candidate",
            "2026-12-20T13:00:00.000Z",
            plenty,
            None,
        )
        .unwrap();
        assert!(parent.join("Savrion-backup-mine").is_dir());
        assert!(
            parent
                .join("Savrion-backup-2026-01-01-000000.partial-not")
                .is_dir()
        );
        assert_eq!(whole(&data).len(), 2);
    }

    #[test]
    fn too_little_room_changes_nothing_and_says_why() {
        let (_dir, data) = first_beta();
        let marker = fs::read(data.join("format.json")).unwrap();
        let why = guard(&data, FORMAT, "candidate", AT, little, None).unwrap_err();
        assert!(
            why.contains("isn't enough free space") && why.contains("Nothing was changed"),
            "{why}"
        );
        assert!(whole(&data).is_empty() && partial(&data).is_empty());
        assert_eq!(fs::read(data.join("format.json")).unwrap(), marker);
        assert_eq!(
            format::newer(&data, 1, "0.1.0"),
            None,
            "the first beta still opens it"
        );
        let since = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        assert_eq!(format::waits(&data, since).as_deref(), Some(why.as_str()));

        // With room the next start goes on, and the message goes away.
        guard(&data, FORMAT, "candidate", AT, plenty, None).unwrap();
        assert_eq!(whole(&data).len(), 1);
        assert_eq!(format::waits(&data, since), None);
    }

    #[test]
    fn an_interrupted_copy_leaves_no_backup_and_is_cleaned_up() {
        let (_dir, data) = first_beta();
        let why = guard(&data, FORMAT, "candidate", AT, plenty, Some(1)).unwrap_err();
        assert!(
            why.contains("didn't work") && why.contains("cut off"),
            "{why}"
        );
        assert!(whole(&data).is_empty() && partial(&data).is_empty());
        assert_eq!(format::older(&data, FORMAT), Some(1));

        // A crash halfway leaves a partial folder: it never counts, and goes at the next start.
        let half = data
            .parent()
            .unwrap()
            .join("Savrion-backup-2026-12-20-150000.partial");
        fs::create_dir_all(half.join("chats")).unwrap();
        fs::write(half.join("list.jsonl"), "half").unwrap();
        fs::write(half.join(ABOUT), "{}").unwrap();
        assert!(whole(&data).is_empty());
        guard(&data, FORMAT, "candidate", AT, plenty, None).unwrap();
        assert!(!half.exists());
        assert_eq!(whole(&data).len(), 1);
    }

    #[test]
    fn nothing_saved_yet_needs_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Savrion");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("window.json"), "{}").unwrap();
        guard(&data, FORMAT, "candidate", AT, little, None).unwrap();
        assert!(whole(&data).is_empty());
    }

    #[test]
    fn restoring_by_renaming_gives_the_first_beta_its_data_back() {
        for marked in [true, false] {
            let (dir, data) = first_beta();
            if !marked {
                // The earliest builds wrote no marker.
                fs::remove_file(data.join("format.json")).unwrap();
            }
            let list = fs::read(data.join("list.jsonl")).unwrap();
            guard(&data, FORMAT, "candidate", AT, plenty, None).unwrap();
            // The change, and work after it.
            format::keep(&data, FORMAT, "candidate").unwrap();
            fs::write(data.join("list.jsonl"), "newer\n").unwrap();
            assert!(
                format::newer(&data, 1, "0.1.0").is_some(),
                "the first beta refuses it now"
            );

            // The guide: quit Savrion, rename the data folder, give the backup its name, move the big folders back.
            let newer = dir.path().join("Savrion-0.1.1");
            fs::rename(&data, &newer).unwrap();
            fs::rename(&whole(&newer)[0], &data).unwrap();
            fs::rename(newer.join("copies"), data.join("copies")).unwrap();

            assert_eq!(
                format::newer(&data, 1, "0.1.0"),
                None,
                "the first beta opens it"
            );
            assert_eq!(data.join("format.json").exists(), marked);
            assert_eq!(fs::read(data.join("list.jsonl")).unwrap(), list);
            assert!(
                data.join("chats/C1.jsonl").is_file() && data.join("copies/T1/big.bin").is_file()
            );
            // The current store reads it too, and a newer version would back it up again before changing it.
            drop(store::Store::open(&data).unwrap());
            assert_eq!(format::older(&data, FORMAT), Some(1));
        }
    }

    #[test]
    fn folder_names() {
        assert_eq!(stamp(AT), "2026-12-20-153000");
        assert!(ours("2026-12-20-153000") && ours("2026-12-20-153000-2"));
        for not in [
            "",
            "mine",
            "2026-12-20-15300",
            "2026-12-20-153000-",
            "2026-12-20-153000x",
            "2026/12/20-153000",
        ] {
            assert!(!ours(not), "{not}");
        }
    }
}
