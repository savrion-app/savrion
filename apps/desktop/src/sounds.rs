//! The system decides whether a notification can make a sound. We can only ask it to be quieter.
use crate::news::Notice;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = "notification-sounds";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choices {
    revision: u32,
    enabled: bool,
    asked: bool,
    done: bool,
    failed: bool,
    automation: bool,
    tray: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    Enabled,
    Asked,
    Done,
    Failed,
    Automation,
    Tray,
}

impl Key {
    pub fn for_notice(n: &Notice) -> Option<Self> {
        match n {
            Notice::Asked { .. } => Some(Self::Asked),
            Notice::Done { .. } => Some(Self::Done),
            Notice::Failed { task, .. } if task.starts_with("auto:") => Some(Self::Automation),
            Notice::Failed { .. } => Some(Self::Failed),
            Notice::Over { .. } => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    key: Key,
    on: bool,
    revision: u32,
}

fn read(data: &Path) -> Result<Choices, String> {
    let mut bytes = Vec::new();
    match std::fs::File::open(data.join(FILE)).and_then(|f| f.take(1025).read_to_end(&mut bytes)) {
        // An old one-byte master switch did not specify any events.
        Ok(n) if n <= 1024 => Ok(serde_json::from_slice::<Choices>(&bytes)
            .ok()
            .filter(|s| s.revision > 0)
            .unwrap_or_default()),
        Ok(_) => Ok(Choices::default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Choices::default()),
        Err(_) => Err("Couldn’t read notification sounds.".into()),
    }
}

// Serialize edits from all windows and keep this profile quiet after a failed write.
struct Pending {
    profile: PathBuf,
    revision: u32,
    key: Key,
    on: bool,
}
static FAILED: Mutex<Option<Pending>> = Mutex::new(None);

fn edit(data: &Path, key: Key, on: bool, revision: u32) -> Result<Choices, String> {
    let error = || "Couldn’t save notification sounds.".to_owned();
    let mut failed = FAILED.lock().map_err(|_| error())?;
    edit_locked(data, key, on, revision, &mut failed)
}

fn edit_locked(
    data: &Path,
    key: Key,
    on: bool,
    revision: u32,
    failed: &mut Option<Pending>,
) -> Result<Choices, String> {
    let error = || "Couldn’t save notification sounds.".to_owned();
    let pending = || Pending {
        profile: data.to_owned(),
        revision,
        key,
        on,
    };
    if let Some(previous) = failed.as_ref()
        && previous.profile == data
        // If a peer already saved a newer revision, the failed click was
        // stale. The disk check below still rejects stale edits.
        && previous.revision >= revision
        && (previous.key, previous.on) != (key, on)
        && (key, on) != (Key::Enabled, false)
    {
        return Err(error());
    }
    let mut next = read(data).inspect_err(|_| {
        if failed.as_ref().is_none_or(|p| p.revision < revision) {
            *failed = Some(pending());
        }
    })?;
    if next.revision != revision {
        return Err("Another window changed notification sounds.".into());
    }
    let field = match key {
        Key::Enabled => &mut next.enabled,
        Key::Asked => &mut next.asked,
        Key::Done => &mut next.done,
        Key::Failed => &mut next.failed,
        Key::Automation => &mut next.automation,
        Key::Tray => &mut next.tray,
    };
    *field = on;
    *failed = Some(pending());
    next.revision = next.revision.checked_add(1).ok_or_else(error)?;
    let bytes = serde_json::to_vec(&next).map_err(|_| error())?;
    computer::save(&data.join(FILE), &bytes).map_err(|_| error())?;
    *failed = None;
    Ok(next)
}

#[tauri::command]
pub fn notification_sounds(edit: Option<Edit>) -> Result<Option<Choices>, String> {
    if !cfg!(any(windows, target_os = "macos", target_os = "linux")) {
        return Ok(None);
    }
    let data = crate::place::data();
    match edit {
        Some(e) => self::edit(&data, e.key, e.on, e.revision),
        None => read(&data),
    }
    .map(Some)
}

/// Whether the user turned the sound of this on.
pub fn wanted(data: &Path, key: Key) -> bool {
    FAILED.lock().is_ok_and(|failed| {
        if failed.as_ref().is_some_and(|p| p.profile == data) {
            return false;
        }
        let s = read(data).unwrap_or_default();
        s.enabled
            && match key {
                Key::Enabled => false,
                Key::Asked => s.asked,
                Key::Done => s.done,
                Key::Failed => s.failed,
                Key::Automation => s.automation,
                Key::Tray => s.tray,
            }
    })
}

/// The page shows a message inside the window about these. One sound for all of them, the one that a notification makes.
/// Not in tests.
#[tauri::command]
pub fn news_sound(kinds: Vec<Key>) {
    let data = crate::place::data();
    if crate::test_place().is_none() && kinds.iter().any(|k| wanted(&data, *k)) {
        play();
    }
}

#[cfg(windows)]
fn play() {
    use windows_sys::Win32::Media::Audio::{
        PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT, SND_SYSTEM,
    };
    let name: Vec<u16> = "Notification.Default".encode_utf16().chain([0]).collect();
    // SAFETY: the name ends with a 0. An alias is looked up before this returns, also when it plays on.
    unsafe {
        PlaySoundW(
            name.as_ptr(),
            std::ptr::null_mut(),
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM,
        );
    }
}

/// The alert sound that the user chose for this Mac.
#[cfg(target_os = "macos")]
pub fn play() {
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        fn NSBeep();
    }
    // SAFETY: it takes nothing, and any thread may call it.
    unsafe { NSBeep() };
}

/// The same sound as a notification, through what this desktop has for it. Without any of these it stays quiet.
#[cfg(target_os = "linux")]
pub fn play() {
    use crate::linux_notify::SOUND;
    std::thread::spawn(|| {
        let file = format!("/usr/share/sounds/freedesktop/stereo/{SOUND}.oga");
        let ways: [(&str, &[&str]); 3] = [
            ("canberra-gtk-play", &["--id", SOUND]),
            ("pw-play", &[&file]),
            ("paplay", &[&file]),
        ];
        for (program, args) in ways {
            let played = crate::hidden::command(program)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            if played.is_ok_and(|s| s.success()) {
                return;
            }
        }
    });
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn play() {}

/// Both the real notification and the silent test log use the same XML.
pub fn apply(data: &Path, key: Key, xml: String, first: bool) -> String {
    if first && wanted(data, key) {
        xml
    } else {
        xml.replacen("</toast>", r#"<audio silent="true"/></toast>"#, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_alone_and_old_preferences_never_enable_events() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        for old in [0u8, 1] {
            std::fs::write(data.join(FILE), [old]).unwrap();
            assert_eq!(read(data).unwrap(), Choices::default());
        }
        let mut current = edit(data, Key::Enabled, true, 0).unwrap();
        let xml = "<toast><visual/></toast>";
        let events = [
            Key::Asked,
            Key::Done,
            Key::Failed,
            Key::Automation,
            Key::Tray,
        ];
        for key in events {
            assert!(apply(data, key, xml.into(), true).contains("silent"));
            let on = edit(data, key, true, current.revision).unwrap();
            assert!(edit(data, key, false, current.revision).is_err());
            for other in events {
                // The message inside the window makes its sound for the same choices.
                assert_eq!(wanted(data, other), key == other);
                assert_eq!(apply(data, other, xml.into(), true) == xml, key == other);
                assert!(apply(data, other, xml.into(), false).contains("silent"));
            }
            let off = edit(data, Key::Enabled, false, on.revision).unwrap();
            assert!(apply(data, key, xml.into(), true).contains("silent"));
            let back = edit(data, Key::Enabled, true, off.revision).unwrap();
            assert_eq!(apply(data, key, xml.into(), true), xml);
            current = edit(data, key, false, back.revision).unwrap();
        }
    }

    #[test]
    fn mute_is_saved_without_changing_the_visible_notice_or_buttons() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let xml = r#"<toast><visual/><actions><action content="Allow"/></actions></toast>"#;
        assert_eq!(read(data), Ok(Choices::default()));
        let fresh = apply(data, Key::Asked, xml.into(), true);
        assert!(fresh.contains(r#"silent="true""#));
        assert!(!data.join(FILE).exists());
        assert!(!edit(data, Key::Enabled, false, 0).unwrap().enabled);
        assert!(!read(data).unwrap().enabled);
        let quiet = apply(data, Key::Asked, xml.into(), true);
        assert_eq!(fresh, quiet);
        assert_eq!(quiet.replace(r#"<audio silent="true"/>"#, ""), xml);
        assert_eq!(quiet.matches("<audio").count(), 1);
        assert!(edit(data, Key::Enabled, true, 1).unwrap().enabled);
        assert!(edit(data, Key::Asked, true, 2).unwrap().asked);
        assert_eq!(apply(data, Key::Asked, xml.into(), true), xml);
        assert_eq!(apply(data, Key::Asked, xml.into(), false), quiet);
    }

    #[test]
    fn a_peer_already_muted_before_a_stale_window_lost_access() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let file = data.join(FILE);
        let mut failed = None;
        let old = edit_locked(data, Key::Enabled, true, 0, &mut failed).unwrap();
        let saved = edit_locked(data, Key::Enabled, false, old.revision, &mut failed).unwrap();

        // Simulate an unreadable preference during B's stale click, then restore A's record.
        let backup = data.join("saved");
        std::fs::rename(&file, &backup).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(edit_locked(data, Key::Enabled, false, old.revision, &mut failed).is_err());
        assert!(failed.is_some());
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&backup, &file).unwrap();
        let shown = read(data).unwrap();
        assert_eq!(shown, saved);
        assert!(!shown.enabled);
        assert!(edit_locked(data, Key::Enabled, true, old.revision, &mut failed).is_err());

        // After reopening, the only switch is off. Its next click must be usable.
        let back = edit_locked(data, Key::Enabled, true, shown.revision, &mut failed).unwrap();
        assert!(back.enabled);
        assert!(failed.is_none());

        // A genuine failed mute must still block unrelated edits.
        std::fs::rename(&file, &backup).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(edit_locked(data, Key::Enabled, false, back.revision, &mut failed).is_err());
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&backup, &file).unwrap();
        assert!(edit_locked(data, Key::Asked, true, back.revision, &mut failed).is_err());
        assert!(edit_locked(data, Key::Enabled, true, back.revision, &mut failed).is_err());
        assert!(failed.is_some());
        let again = edit_locked(data, Key::Enabled, false, back.revision, &mut failed).unwrap();
        assert!(!again.enabled);
        assert!(failed.is_none());

        // The stale click could also have been on a switch now hidden by the master.
        std::fs::rename(&file, &backup).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(edit_locked(data, Key::Tray, true, back.revision, &mut failed).is_err());
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&backup, &file).unwrap();
        let now = edit_locked(data, Key::Enabled, true, again.revision, &mut failed).unwrap();
        assert!(now.enabled && !now.tray);
        assert!(failed.is_none());
    }

    #[test]
    fn saved_mute_survives_reload_without_enabling_other_profiles_or_replays() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let fresh = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let xml = "<toast><visual/></toast>";
        let silent = r#"<toast><visual/><audio silent="true"/></toast>"#;
        let events = [
            Key::Asked,
            Key::Done,
            Key::Failed,
            Key::Automation,
            Key::Tray,
        ];
        let a = edit(data, Key::Enabled, true, 0).unwrap();
        let b = edit(data, Key::Asked, true, a.revision).unwrap();
        let c = edit(data, Key::Tray, true, b.revision).unwrap();
        let muted = edit(data, Key::Enabled, false, c.revision).unwrap();
        assert!(edit(data, Key::Enabled, true, c.revision).is_err());
        assert_eq!(read(data).unwrap(), muted);

        // Only the saved bytes survive a restart. No live desktop or audio API.
        let reload = fresh.path();
        std::fs::copy(data.join(FILE), reload.join(FILE)).unwrap();
        let restored = read(reload).unwrap();
        assert_eq!(restored, muted);
        assert!(!restored.enabled && restored.asked && restored.tray);
        for key in events {
            assert_eq!(apply(reload, key, xml.into(), true), silent);
        }
        edit(reload, Key::Enabled, true, restored.revision).unwrap();
        for key in events {
            let opted_in = matches!(key, Key::Asked | Key::Tray);
            let expected = if opted_in { xml } else { silent };
            assert_eq!(apply(reload, key, xml.into(), true), expected);
            assert_eq!(apply(reload, key, xml.into(), false), silent);
            assert_eq!(apply(data, key, xml.into(), true), silent);
            assert_eq!(apply(other.path(), key, xml.into(), true), silent);
        }
        assert!(!other.path().join(FILE).exists());
    }

    #[test]
    fn damaged_or_unreadable_preferences_keep_the_notice_quiet() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        std::fs::write(data.join(FILE), b"bad").unwrap();
        assert_eq!(read(data), Ok(Choices::default()));
        let blocked = data.join("folder");
        std::fs::create_dir_all(blocked.join(FILE)).unwrap();
        assert!(edit(&blocked, Key::Enabled, true, 0).is_err());
        assert!(
            apply(&blocked, Key::Asked, "<toast></toast>".into(), true)
                .contains(r#"silent="true""#)
        );
    }
}
