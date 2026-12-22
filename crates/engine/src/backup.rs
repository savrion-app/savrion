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
//! - **Once:** no new backup while the newest one is of the same data for the same change. The first backup of this change
//!   and the newest stay: only the first has the bytes from before this version first ran.
//! - **Sign-ins:** `accounts/` holds the agents' sign-in files, so it's never copied. After a restore the user signs in
//!   again. Wiping an account or uninstalling then leaves no copy of a sign-in behind.
//! - **Only ours:** a folder counts as a backup, and may be replaced or cleaned up, only when it's a real folder (never a
//!   link or junction) in the data folder's own parent, owned by this user, with a `backup.json` that names this user and
//!   the random id in `<data>/backup-id`. Anything else there, also with the right name, is left alone.

use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Not copied: big or made again, or only there while Savrion runs.
const LEFT_OUT: [&str; 21] = [
    // Sign-in files of the agents: never in a copy that outlives an account wipe or an uninstall.
    "accounts",
    // Spare npm installs (`setup/spare.rs`): big, and made again.
    "ready",
    "copies",
    "snaps",
    "mirrors",
    "aside",
    "trash",
    "webview",
    "browser",
    "update",
    // An agent during its update, whole (`updates.rs`).
    "before-update",
    "lock",
    "engine.lock",
    "window.lock",
    "engine.address",
    "engine.sock",
    "engine.log",
    agents::leftovers::FILE,
    ABOUT,
    crate::format::WAITS,
    crate::format::BUSY,
];

/// In each backup: what it is, and of which data.
const ABOUT: &str = "backup.json";
/// In the data folder: a random id that each backup of it names. It's copied too, so a restored folder keeps it.
const ID: &str = "backup-id";
const KEEP: usize = 2;
/// Room that stays free after the copy, so Savrion can go on writing.
const SPARE: u64 = 100 << 20;
const PARTIAL: &str = ".partial";
/// How often the backup says how far it is. The window shows it.
const PROGRESS_EVERY: std::time::Duration = std::time::Duration::from_millis(500);
// The window must never think that the backup stopped.
const _: () = assert!(PROGRESS_EVERY.as_millis() < crate::format::BUSY_EVERY.as_millis());

/// `BUSY` in the data folder, written again while the backup goes: the window waits for it instead of saying that the
/// engine doesn't answer, and shows how far it is. Also while the files are counted and while they are saved to disk.
struct Busy {
    path: PathBuf,
    began: String,
    told: Instant,
}

impl Busy {
    fn begin(data: &Path, began: &str) -> Self {
        let busy = Self {
            path: data.join(crate::format::BUSY),
            began: began.to_owned(),
            told: Instant::now(),
        };
        busy.write(0, 0);
        busy
    }

    fn write(&self, done: u64, of: u64) {
        let _ = fs::write(&self.path, crate::format::busy_text(&self.began, done, of));
    }

    /// Now and then, not for each file.
    fn tell(&mut self, done: u64, of: u64) {
        if self.told.elapsed() >= PROGRESS_EVERY {
            self.write(done, of);
            self.told = Instant::now();
        }
    }

    fn end(self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Each step that writes. The tests stop at each one in turn, as a crash there would (`backup_fuzz.rs`).
#[cfg(test)]
use fuzz::crash::step;
#[cfg(not(test))]
fn step(_: &str) {}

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
        step("no change: message removed");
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
            step("logged");
            let _ = fs::remove_file(&waits);
            step("message removed");
            Ok(())
        }
        Err(failed) => {
            let text = failed.text();
            let _ = fs::write(&waits, &text);
            step("message written");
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

/// Backups and leftovers that Savrion made of this data folder, in the folder around it: (complete ones oldest first,
/// partial ones). Only folders right in `parent` that `made_here` accepts.
fn backups(parent: &Path, prefix: &str, id: &str, me: &str) -> (Vec<PathBuf>, Vec<PathBuf>) {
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
        let path = parent.join(entry.file_name());
        match rest.strip_suffix(PARTIAL) {
            Some(rest) if ours(rest) && made_here(&path, id, me) => partial.push(path),
            None if ours(rest) && made_here(&path, id, me) => whole.push(path),
            _ => {}
        }
    }
    whole.sort();
    (whole, partial)
}

/// A link, or on Windows any reparse point such as a junction.
fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE: u32 = 0x400;
        meta.is_symlink() || meta.file_attributes() & REPARSE != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

/// Savrion made this folder, as this user, of the data folder with this id: a real folder and a plain marker file, both
/// owned by this user, and the marker names the id and the user. Without an id or a user, nothing is.
fn made_here(dir: &Path, id: &str, me: &str) -> bool {
    if id.is_empty() || me.is_empty() {
        return false;
    }
    let plain = |path: &Path, folder: bool| {
        fs::symlink_metadata(path).is_ok_and(|m| {
            let kind = if folder { m.is_dir() } else { m.is_file() };
            kind && !linked(&m) && owned(path, &m)
        })
    };
    let marker = dir.join(ABOUT);
    if !plain(dir, true) || !plain(&marker, false) {
        return false;
    }
    let about: Value = fs::read(&marker)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    about["id"] == id && about["owner"] == me
}

/// The id of this data folder, made the first time.
fn data_id(data: &Path) -> Result<String, String> {
    let file = data.join(ID);
    let kept = fs::symlink_metadata(&file)
        .ok()
        .filter(|m| m.is_file() && !linked(m))
        .and_then(|_| fs::read_to_string(&file).ok());
    if let Some(id) = kept.as_deref().map(str::trim)
        && id.len() == 32
        && id.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Ok(id.into());
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("Can't make an id for the backups: {e}"))?;
    let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    computer::save(&file, id.as_bytes())
        .map_err(|e| format!("Can't save {}: {e}", file.display()))?;
    step("id saved");
    Ok(id)
}

/// Who runs Savrion: the user id on Unix, the SID of the user on Windows. None: it can't be told.
#[cfg(unix)]
fn me() -> Option<String> {
    // SAFETY: geteuid has no arguments or preconditions.
    Some(unsafe { libc::geteuid() }.to_string())
}

#[cfg(unix)]
fn owned(_: &Path, meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no arguments or preconditions.
    meta.uid() == unsafe { libc::geteuid() }
}

#[cfg(windows)]
fn me() -> Option<String> {
    owner::token(windows_sys::Win32::Security::TokenUser)
}

/// Owned by the user, or by the default owner of what this process makes (the Administrators when it runs elevated).
#[cfg(windows)]
fn owned(path: &Path, _: &fs::Metadata) -> bool {
    use windows_sys::Win32::Security::{TokenOwner, TokenUser};
    let Some(of) = owner::of(path) else {
        return false;
    };
    [TokenUser, TokenOwner]
        .into_iter()
        .any(|class| owner::token(class).is_some_and(|sid| sid == of))
}

#[cfg(windows)]
mod owner {
    use std::path::Path;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// A SID as text, such as `S-1-5-21-…`.
    ///
    /// # Safety
    /// `sid` points to a valid SID.
    unsafe fn text(sid: PSID) -> Option<String> {
        let mut out = std::ptr::null_mut();
        // SAFETY: as the caller promised; `out` is ours to fill and is freed below.
        unsafe {
            if ConvertSidToStringSidW(sid, &mut out) == 0 {
                return None;
            }
            let len = (0..).take_while(|i| *out.add(*i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(out, len));
            LocalFree(out.cast());
            Some(text)
        }
    }

    /// The SID that this process's token names for `class`: `TokenUser` or `TokenOwner`. Both begin with a SID pointer.
    pub fn token(class: TOKEN_INFORMATION_CLASS) -> Option<String> {
        // SAFETY: every pointer is to a local that lives long enough, and every result is checked. The buffer is aligned
        // for the pointer that TOKEN_USER and TOKEN_OWNER begin with.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut buffer = [0u64; 64];
            let mut size = 0;
            let ok = GetTokenInformation(
                token,
                class,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer) as u32,
                &mut size,
            );
            CloseHandle(token);
            if ok == 0 {
                return None;
            }
            text(*buffer.as_ptr().cast::<PSID>())
        }
    }

    /// Who owns this file or folder.
    pub fn of(path: &Path) -> Option<String> {
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let (mut sid, mut described) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: the name ends with a zero. The owner points into `described`, which is freed after it's read.
        unsafe {
            let failed = GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut sid,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut described,
            );
            if failed != 0 {
                return None;
            }
            let owner = if sid.is_null() { None } else { text(sid) };
            LocalFree(described.cast());
            owner
        }
    }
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

/// Every file and folder under `from`, except what is left out. What disappears while the walk goes, such as a file
/// that the window saves as `.new` and renames, is skipped: it isn't data that the copy misses.
fn walk(
    from: &Path,
    top: bool,
    each: &mut dyn FnMut(&Path, &fs::Metadata) -> Result<(), String>,
) -> Result<(), String> {
    let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    let entries = match fs::read_dir(from) {
        Err(e) if !top && gone(&e) => return Ok(()),
        other => other.map_err(|e| format!("Can't read {}: {e}", from.display()))?,
    };
    for entry in entries {
        let entry = entry.map_err(|e| format!("Can't read {}: {e}", from.display()))?;
        let name = entry.file_name();
        if top && LEFT_OUT.iter().any(|n| name == *n) {
            continue;
        }
        let path = entry.path();
        // Links and junctions aren't followed: they can lead out of the data folder.
        let meta = match fs::symlink_metadata(&path) {
            Err(e) if gone(&e) => continue,
            other => other.map_err(|e| format!("Can't read {}: {e}", path.display()))?,
        };
        if linked(&meta) {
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
    let id = data_id(data).map_err(Failed::Copy)?;
    let me = me().unwrap_or_default();
    let (whole, partial) = backups(parent, &prefix, &id, &me);
    // Left by a copy that was cut off.
    for half in partial {
        let _ = fs::remove_dir_all(half);
        step("leftover removed");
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

    // Before the files are counted: with many chats that alone takes a while.
    let mut busy = Busy::begin(data, now);
    step("busy written");
    let (mut bytes, mut all) = (0, 0u64);
    let counted = walk(data, true, &mut |_, meta| {
        if meta.is_file() {
            (bytes, all) = (bytes + meta.len(), all + 1);
        }
        busy.tell(0, 0);
        Ok(())
    });
    if let Err(why) = counted {
        busy.end();
        return Err(Failed::Copy(why));
    }
    let need = bytes + SPARE;
    if let Some(free) = room(parent)
        && free < need
    {
        busy.end();
        return Err(Failed::Room { need, free });
    }
    // Copying a file and saving it to disk are a step each.
    let of = (all * 2).max(1);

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
        step("partial folder made");
        // First, so that what a crash leaves is known as ours and cleaned up.
        let mark = json!({ "id": id, "owner": me, "partial": true });
        computer::save(&temp.join(ABOUT), mark.to_string().as_bytes())
            .map_err(|e| format!("Can't save {}: {e}", temp.join(ABOUT).display()))?;
        step("mark saved");
        let mut files = 0u64;
        let mut copies = vec![];
        walk(data, true, &mut |path, meta| {
            busy.tell(files.min(all), of);
            let rel = path.strip_prefix(data).map_err(|e| e.to_string())?;
            let into = temp.join(rel);
            if meta.is_dir() {
                fs::create_dir(&into).map_err(|e| format!("Can't make {}: {e}", into.display()))?;
                step("folder copied");
                return Ok(());
            }
            if stop_after.is_some_and(|most| files >= most) {
                return Err("The copy was cut off.".into());
            }
            match copy_file(path, &into) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && !into.exists() => {
                    return Ok(());
                }
                other => other.map_err(|e| format!("Can't copy {}: {e}", path.display()))?,
            }
            step("file copied");
            copies.push(into);
            files += 1;
            Ok(())
        })?;
        // On disk before the folder gets its name. Once at the end: by then the system has written most of it.
        for (n, copy) in copies.iter().enumerate() {
            busy.tell(all + (n as u64).min(all), of);
            fs::OpenOptions::new()
                .write(true)
                .open(copy)
                .and_then(|f| f.sync_all())
                .map_err(|e| format!("Can't save {}: {e}", copy.display()))?;
            step("file synced");
        }
        let about = json!({
            "id": id, "owner": me, "from": from, "to": to, "by": by, "made": now, "files": files, "bytes": bytes,
            "state": now_state,
        });
        computer::save(&temp.join(ABOUT), about.to_string().as_bytes())
            .map_err(|e| format!("Can't save {}: {e}", temp.join(ABOUT).display()))?;
        step("about saved");
        computer::rename(&temp, &target)
            .map_err(|e| format!("Can't name {}: {e}", target.display()))?;
        step("backup named");
        Ok::<_, String>(files)
    })();
    busy.end();
    step("busy removed");
    let files = match copied {
        Ok(files) => files,
        Err(why) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(Failed::Copy(why));
        }
    };

    // Only after the new one is complete, and only backups that Savrion made of this data. `remove_dir_all` doesn't
    // follow links or junctions inside.
    let (whole, _) = backups(parent, &prefix, &id, &me);
    // The first backup of this change holds the data from before this version first ran. A start that stopped after its
    // backup and before the change may have written to the data, and so may the older version in between: the backups
    // after it hold those bytes, not the first ones. So the first one stays, with the newest.
    let first = whole.iter().find(|b| {
        let about = fs::read(b.join(ABOUT)).ok();
        let about: Value = about
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        about["from"] == from && about["to"] == to
    });
    let mut keep: Vec<&PathBuf> = whole.iter().rev().take(KEEP).collect();
    if let Some(first) = first
        && !keep.contains(&first)
    {
        keep.pop();
        keep.push(first);
    }
    for old in whole
        .iter()
        .filter(|old| !keep.contains(old) && **old != target)
    {
        let _ = fs::remove_dir_all(old);
        step("old backup removed");
    }
    Ok(Done::Made {
        at: target,
        files,
        bytes,
    })
}

/// Only the content. `make` puts it on disk before the folder gets its name.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = fs::File::open(from)?;
    let mut copy = fs::File::create_new(to)?;
    std::io::copy(&mut source, &mut copy)?;
    Ok(())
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
#[path = "backup_fuzz.rs"]
mod fuzz;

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
        // As 0.1.0 wrote it: without the copy of `format::keep`.
        fs::write(data.join("format.json"), r#"{"by":"0.1.0","format":1}"#).unwrap();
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
        // Made again, or kept beside the data: spare installs, shared Git objects, the in-app browser.
        for (folder, file) in [
            ("ready/R1/node_modules", "big.js"),
            ("mirrors/P1.git/objects", "pack"),
            ("browser", "cookies"),
        ] {
            fs::create_dir_all(data.join(folder)).unwrap();
            fs::write(data.join(folder).join(file), "x").unwrap();
        }
        // Sign-ins of the agents: a pretend one.
        fs::create_dir_all(data.join("accounts").join("claude-work")).unwrap();
        fs::write(
            data.join("accounts")
                .join("claude-work")
                .join(".credentials.json"),
            "pretend",
        )
        .unwrap();
        (dir, data)
    }

    fn found(data: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let id = fs::read_to_string(data.join(ID)).unwrap_or_default();
        backups(
            data.parent().unwrap(),
            "Savrion-backup-",
            id.trim(),
            &me().unwrap(),
        )
    }

    fn whole(data: &Path) -> Vec<PathBuf> {
        found(data).0
    }

    fn partial(data: &Path) -> Vec<PathBuf> {
        found(data).1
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
        for out in [
            "copies",
            "webview",
            "engine.log",
            "accounts",
            "ready",
            "mirrors",
            "browser",
            format::BUSY,
        ] {
            assert!(!b.join(out).exists(), "{out} is left out");
        }
        let about: Value = serde_json::from_slice(&fs::read(b.join(ABOUT)).unwrap()).unwrap();
        assert_eq!(
            (about["from"].as_u64(), about["to"].as_u64()),
            (Some(1), Some(FORMAT))
        );
        let log = fs::read_to_string(data.join("engine.log")).unwrap();
        // The list, a chat, a task, the format marker and the backup id.
        assert!(log.contains("Backed up 5 files"), "{log}");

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
    fn the_first_and_the_newest_backup_stay() {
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
                "Savrion-backup-2026-12-20-100000",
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
    fn planted_folders_are_never_counted_replaced_or_deleted() {
        let (_dir, data) = first_beta();
        let parent = data.parent().unwrap().to_path_buf();
        // Someone else's folders, named as the newest backups. The newest claims to hold this very data, and one even
        // guesses the shape of our mark.
        let planted = [
            "Savrion-backup-2099-01-01-000000",
            "Savrion-backup-2099-01-01-000001",
            "Savrion-backup-2099-01-01-000002.partial",
        ];
        for p in planted {
            fs::create_dir(parent.join(p)).unwrap();
            fs::write(parent.join(p).join("keep.txt"), "theirs").unwrap();
        }
        let guessed =
            json!({ "id": "0".repeat(32), "owner": me().unwrap(), "from": 1, "to": FORMAT });
        fs::write(parent.join(planted[0]).join(ABOUT), guessed.to_string()).unwrap();
        let same = json!({ "from": 1, "to": FORMAT, "state": state(&data) });
        fs::write(parent.join(planted[1]).join(ABOUT), same.to_string()).unwrap();
        fs::write(parent.join(planted[2]).join(ABOUT), "{}").unwrap();

        for (i, at) in [
            "2026-12-20T10:00:00.000Z",
            "2026-12-20T11:00:00.000Z",
            "2026-12-20T12:00:00.000Z",
        ]
        .into_iter()
        .enumerate()
        {
            fs::write(data.join("list.jsonl"), "x".repeat(i + 1)).unwrap();
            guard(&data, FORMAT, "candidate", at, plenty, None).unwrap();
        }
        // Ours: made each time, and only ours were rotated.
        let names: Vec<_> = whole(&data)
            .iter()
            .map(|p| p.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(
            names,
            [
                "Savrion-backup-2026-12-20-100000",
                "Savrion-backup-2026-12-20-120000"
            ]
        );
        assert!(parent.join(names[1].clone()).join("list.jsonl").is_file());
        for p in planted {
            assert!(parent.join(p).join("keep.txt").is_file(), "{p} stays");
        }

        // A link (on Windows also a junction) named as a backup is never counted, even when it leads to one of ours.
        let link = parent.join("Savrion-backup-2098-01-01-000000");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(parent.join(&names[1]), &link).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(parent.join(&names[1]), &link).is_ok();
        if made {
            assert!(!whole(&data).contains(&link));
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
            assert!(fs::symlink_metadata(&link).is_ok(), "the link stays");
            assert_eq!(whole(&data).len(), 2);
        }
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

        // A crash halfway leaves a partial folder with our mark: it never counts, and goes at the next start.
        let parent = data.parent().unwrap();
        let half = parent.join("Savrion-backup-2026-12-20-150000.partial");
        fs::create_dir_all(half.join("chats")).unwrap();
        fs::write(half.join("list.jsonl"), "half").unwrap();
        let id = data_id(&data).unwrap();
        let mark = json!({ "id": id, "owner": me().unwrap(), "partial": true });
        fs::write(half.join(ABOUT), mark.to_string()).unwrap();
        // One without our mark isn't ours to remove.
        let other = parent.join("Savrion-backup-2026-12-20-140000.partial");
        fs::create_dir(&other).unwrap();
        fs::write(other.join(ABOUT), "{}").unwrap();
        assert!(whole(&data).is_empty());
        guard(&data, FORMAT, "candidate", AT, plenty, None).unwrap();
        assert!(!half.exists() && other.join(ABOUT).is_file());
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
            let guide = fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/what-changed.md"),
            )
            .unwrap();
            let step = guide
                .lines()
                .find(|l| l.starts_with("4. Move the folders"))
                .unwrap();
            for folder in ["copies", "snaps", "mirrors", "aside", "webview", "browser"] {
                assert!(
                    step.contains(&format!("`{folder}`")),
                    "the guide moves {folder} back"
                );
                if newer.join(folder).exists() {
                    fs::rename(newer.join(folder), data.join(folder)).unwrap();
                }
            }
            // Everything the backup leaves out and that isn't made again is moved back by the guide, except sign-ins.
            for out in LEFT_OUT {
                let again =
                    ["ready", "trash", "update", "before-update", "accounts"].contains(&out);
                assert!(
                    again
                        || out.contains('.')
                        || step.contains(&format!("`{out}`"))
                        || out == "lock",
                    "{out}"
                );
            }
            assert!(guide.contains("Sign in to each of your agent accounts again"));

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
            assert!(data.join("mirrors/P1.git/objects/pack").is_file());
            assert!(data.join("browser/cookies").is_file());
            assert!(
                !data.join("accounts").exists(),
                "a restore asks for a new sign-in"
            );
            // The current store reads it too, and a newer version would back it up again before changing it.
            drop(store::Store::open(&data).unwrap());
            assert_eq!(format::older(&data, FORMAT), Some(1));
        }
    }

    #[test]
    fn what_disappears_during_the_walk_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..40).map(|i| format!("f{i:02}.json.new")).collect();
        for n in &names {
            fs::write(dir.path().join(n), "x").unwrap();
        }
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/a"), "x").unwrap();
        let mut seen = 0;
        // As the window does: the files are renamed away while the walk goes.
        walk(dir.path(), true, &mut |path, _| {
            if seen == 0 {
                for n in &names {
                    let _ = fs::remove_file(dir.path().join(n));
                }
                let _ = fs::remove_dir_all(dir.path().join("sub"));
            }
            seen += 1;
            assert!(path.exists() || seen == 1, "{} is gone", path.display());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn the_backup_says_how_far_it_is_while_it_counts_copies_and_saves() {
        let (_dir, data) = first_beta();
        let mut busy = Busy::begin(&data, AT);
        assert!(format::backing_up(&data));
        assert_eq!(format::backup_progress(&data), None, "still counting");
        busy.told = Instant::now() - PROGRESS_EVERY;
        busy.tell(3, 10);
        assert_eq!(format::backup_progress(&data), Some((3, 10)));
        busy.tell(4, 10);
        assert_eq!(
            format::backup_progress(&data),
            Some((3, 10)),
            "not for each file"
        );
        busy.end();
        assert!(!data.join(format::BUSY).exists());
        // A whole backup leaves nothing behind, and says nothing after it.
        guard(&data, FORMAT, "candidate", AT, plenty, None).unwrap();
        assert!(!data.join(format::BUSY).exists() && format::backup_progress(&data).is_none());
        // One without room leaves no busy file either.
        let (_dir, data) = first_beta();
        assert!(guard(&data, FORMAT, "candidate", AT, little, None).is_err());
        assert!(!data.join(format::BUSY).exists());
    }

    #[test]
    fn the_window_knows_while_the_backup_runs() {
        let (_dir, data) = first_beta();
        assert!(!format::backing_up(&data));
        fs::write(data.join(format::BUSY), AT).unwrap();
        assert!(format::backing_up(&data));
        guard(&data, FORMAT, "candidate", AT, plenty, None).unwrap();
        assert!(!data.join(format::BUSY).exists() && !format::backing_up(&data));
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
