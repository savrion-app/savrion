//! The Recycle Bin of the system. What goes in it can come back; when it can't take something, nothing happens to that, and
//! the user decides.

use std::io::Result;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Put {
    /// Where it lies in the bin now. None: the system didn't say.
    In(Option<PathBuf>),
    /// This place has no bin, or it's too large for it. It's still where it was.
    NoBin,
}

/// `path`: whole and real, and nothing in it is a link.
pub fn put(path: &Path) -> Result<Put> {
    #[cfg(windows)]
    return windows_bin::put(path);
    #[cfg(target_os = "linux")]
    return match desktop_trash() {
        Some(trash) => trash_in(&trash, path),
        None => Ok(Put::NoBin),
    };
    #[cfg(target_os = "macos")]
    return mac_trash(path);
}

/// After it was taken out again: what the bin wrote about it.
pub fn forget(inside: &Path) {
    #[cfg(windows)]
    {
        // `$R1A2B3C.txt` is the file, and `$I1A2B3C.txt` says where it was.
        let name = inside.file_name().and_then(|n| n.to_str());
        if let Some(rest) = name.and_then(|n| n.strip_prefix("$R")) {
            let _ = std::fs::remove_file(inside.with_file_name(format!("$I{rest}")));
        }
    }
    #[cfg(target_os = "linux")]
    if let Some(info) = info_of(inside) {
        let _ = std::fs::remove_file(info);
    }
    #[cfg(target_os = "macos")]
    let _ = inside;
}

#[cfg(windows)]
mod windows_bin {
    use super::*;
    use crate::hub::lock;
    use std::io::Error;
    use std::sync::{Arc, Mutex};
    use windows::Win32::Foundation::{E_ABORT, ERROR_SUCCESS};
    use windows::Win32::Storage::FileSystem::{
        GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx,
    };
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
    };
    use windows::Win32::UI::Shell::{
        FILEOPERATION_FLAGS, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
        IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        SHCreateItemFromParsingName, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };
    use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, implement};

    #[derive(Default)]
    struct Said {
        no_bin: bool,
        place: Option<PathBuf>,
    }

    /// Hears about each step, and stops a delete that wouldn't go to the bin.
    #[implement(IFileOperationProgressSink)]
    struct Hears(Arc<Mutex<Said>>);

    type Done = windows::core::Result<()>;

    #[allow(non_snake_case)]
    impl IFileOperationProgressSink_Impl for Hears_Impl {
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Done {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                lock(&self.0).no_bin = true;
                return Err(E_ABORT.into());
            }
            Ok(())
        }
        fn PostDeleteItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            done: HRESULT,
            new: Ref<IShellItem>,
        ) -> Done {
            if done.is_ok()
                && let Some(item) = new.as_ref()
            {
                lock(&self.0).place = path_of(item);
            }
            Ok(())
        }
        fn StartOperations(&self) -> Done {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> Done {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Done {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Done {
            Ok(())
        }
        fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Done {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Done {
            Ok(())
        }
        fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Done {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Done {
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Done {
            Ok(())
        }
        fn PostNewItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: &PCWSTR,
            _: u32,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Done {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> Done {
            Ok(())
        }
        fn ResetTimer(&self) -> Done {
            Ok(())
        }
        fn PauseTimer(&self) -> Done {
            Ok(())
        }
        fn ResumeTimer(&self) -> Done {
            Ok(())
        }
    }

    fn path_of(item: &IShellItem) -> Option<PathBuf> {
        // SAFETY: a plain call. The text is ours to free, after it was copied.
        unsafe {
            let text = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = text.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(text.0.cast()));
            path
        }
    }

    pub fn put(path: &Path) -> Result<Put> {
        // The shell doesn't take `\\?\`, and without it a longer path or an odd name could mean something else.
        let whole = path.to_string_lossy();
        let plain = whole.strip_prefix(r"\\?\").unwrap_or(&whole).to_owned();
        if plain.starts_with(r"UNC\") || plain.len() >= 260 || !fits(path, &plain) {
            return Ok(Put::NoBin);
        }
        // A thread of its own: the shell wants another way of COM than the rest of the engine.
        let done = std::thread::spawn(move || recycle(&plain)).join();
        let said = done.map_err(|_| Error::other("the Recycle Bin didn't answer"))??;
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Put::In(said.place)),
            _ if said.no_bin => Ok(Put::NoBin),
            _ => Err(Error::other("a program has it open")),
        }
    }

    fn recycle(path: &str) -> Result<Said> {
        let said = Arc::new(Mutex::new(Said::default()));
        // SAFETY: COM begins and ends on this thread, and every object is gone before it ends.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
            let work = || -> windows::core::Result<()> {
                let all: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                let flags =
                    FOF_NO_UI | FILEOPERATION_FLAGS(FOFX_RECYCLEONDELETE.0 | FOFX_EARLYFAILURE.0);
                all.SetOperationFlags(flags)?;
                let item: IShellItem =
                    SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>)?;
                let hears: IFileOperationProgressSink = Hears(said.clone()).into();
                all.DeleteItem(&item, &hears)?;
                all.PerformOperations()
            };
            let done = work();
            CoUninitialize();
            // Stopped by us: that is an answer and no error.
            if !lock(&said).no_bin {
                done?;
            }
        }
        Ok(std::mem::take(&mut *lock(&said)))
    }

    const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";

    /// Whether the settings of this drive's bin leave room for it. Windows deletes at once what is too large, and then it's
    /// too late to ask.
    fn fits(path: &Path, plain: &str) -> bool {
        let off = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];
        if off
            .iter()
            .any(|k| number(*k, POLICY, "NoRecycleFiles") == Some(1))
        {
            return false;
        }
        let Some(volume) = volume(plain) else {
            return false;
        };
        let key = format!(r"{EXPLORER}\BitBucket\Volume\{volume}");
        if number(HKEY_CURRENT_USER, &key, "NukeOnDelete") == Some(1) {
            return false;
        }
        // Not used yet: then Windows makes one, and says itself when it can't.
        let Some(most) = number(HKEY_CURRENT_USER, &key, "MaxCapacity") else {
            return true;
        };
        size(path, u64::from(most) << 20) < u64::from(most) << 20
    }

    /// The size of all of it, or `most` as soon as it's that large.
    fn size(path: &Path, most: u64) -> u64 {
        let (mut sum, mut to_read) = (0, vec![path.to_path_buf()]);
        while let Some(at) = to_read.pop() {
            match std::fs::symlink_metadata(&at) {
                Ok(m) if m.is_dir() => {
                    let inside = std::fs::read_dir(&at).into_iter().flatten().flatten();
                    to_read.extend(inside.map(|e| e.path()));
                }
                Ok(m) if m.is_file() => sum += m.len(),
                _ => {}
            }
            if sum >= most {
                return most;
            }
        }
        sum
    }

    /// Such as `{1b2c...}`.
    fn volume(plain: &str) -> Option<String> {
        let (mut top, mut name) = ([0u16; 260], [0u16; 60]);
        // SAFETY: both have the length that goes with the call.
        unsafe {
            GetVolumePathNameW(&HSTRING::from(plain), &mut top).ok()?;
            GetVolumeNameForVolumeMountPointW(PCWSTR(top.as_ptr()), &mut name).ok()?;
        }
        let name = String::from_utf16_lossy(&name);
        Some(name[name.find('{')?..=name.find('}')?].into())
    }

    fn number(root: HKEY, key: &str, name: &str) -> Option<u32> {
        let (mut value, mut size) = (0u32, 4u32);
        // SAFETY: `value` is as large as `size` says.
        let done = unsafe {
            let (key, name) = (HSTRING::from(key), HSTRING::from(name));
            let to = Some((&raw mut value).cast());
            RegGetValueW(
                root,
                &key,
                &name,
                RRF_RT_REG_DWORD,
                None,
                to,
                Some(&mut size),
            )
        };
        (done == ERROR_SUCCESS).then_some(value)
    }

    #[test]
    fn it_goes_in_the_bin_and_comes_back() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().canonicalize().unwrap().join("savrion test é");
        std::fs::create_dir_all(folder.join("in")).unwrap();
        std::fs::write(folder.join("in/a.txt"), "words").unwrap();
        let Put::In(Some(place)) = put(&folder).unwrap() else {
            panic!("no bin")
        };
        assert!(!folder.exists());
        assert!(
            place.to_string_lossy().contains("$Recycle.Bin"),
            "{place:?}"
        );
        std::fs::rename(&place, &folder).unwrap();
        forget(&place);
        assert_eq!(std::fs::read(folder.join("in/a.txt")).unwrap(), b"words");
        let info = place
            .to_string_lossy()
            .replace("$R", "$I")
            .replace("$Iecycle", "$Recycle");
        assert!(
            !Path::new(&info).exists(),
            "nothing of the test stays in the bin: {info}"
        );
    }

    #[test]
    fn what_does_not_fit_or_is_open_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        assert!(matches!(
            put(Path::new(r"\\?\UNC\nowhere\share\a.txt")).unwrap(),
            Put::NoBin
        ));
        let long = top.join("a".repeat(120)).join("b".repeat(120));
        std::fs::create_dir_all(&long).unwrap();
        assert!(matches!(put(&long).unwrap(), Put::NoBin) && long.exists());
        std::fs::write(top.join("a"), [0; 100]).unwrap();
        assert_eq!((size(&top, 1000), size(&top, 50)), (100, 50));
        assert!(volume(&top.to_string_lossy()[4..]).unwrap().len() == 38);
        // Somebody has it open and lets nobody delete it.
        use std::os::windows::fs::OpenOptionsExt;
        let open = std::fs::File::options()
            .read(true)
            .share_mode(1)
            .open(top.join("a"))
            .unwrap();
        assert!(put(&top.join("a")).is_err() && top.join("a").exists());
        drop(open);
    }
}

/// Through the system itself, because a program may not look in the Trash folder.
#[cfg(target_os = "macos")]
fn mac_trash(path: &Path) -> Result<Put> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    /// `NSFeatureUnsupportedError` of Foundation, which the library doesn't name.
    const NO_TRASH: isize = 3328;
    let text = path.to_str().ok_or(std::io::ErrorKind::InvalidInput)?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let mut new = None;
    let done =
        NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, Some(&mut new));
    match done {
        Ok(()) => {
            let place = new
                .and_then(|u| u.path())
                .map(|p| PathBuf::from(p.to_string()));
            Ok(Put::In(place))
        }
        // Such as a drive on the network.
        Err(e) if e.code() == NO_TRASH => Ok(Put::NoBin),
        Err(e) => Err(std::io::Error::other(e.localizedDescription().to_string())),
    }
}

// ---------- the trash of the Linux desktops: https://specifications.freedesktop.org/trash-spec

#[cfg(target_os = "linux")]
fn desktop_trash() -> Option<PathBuf> {
    let whole = |v: &str| {
        std::env::var_os(v)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let data = whole("XDG_DATA_HOME").or_else(|| Some(whole("HOME")?.join(".local/share")))?;
    Some(data.join("Trash"))
}

/// Only by a rename, so on the drive of the user's own folder. Another drive can have a trash of its own, but not every
/// desktop shows that one.
#[cfg(any(target_os = "linux", test))]
fn trash_in(trash: &Path, path: &Path) -> Result<Put> {
    use std::io::{Error, ErrorKind, Write};
    let (files, info) = (trash.join("files"), trash.join("info"));
    for dir in [&files, &info] {
        if std::fs::create_dir_all(dir).is_err() {
            return Ok(Put::NoBin);
        }
    }
    let name = path
        .file_name()
        .ok_or(ErrorKind::InvalidInput)?
        .to_string_lossy();
    let from: String = path.to_string_lossy().bytes().map(coded).collect();
    let now = crate::time::now();
    for n in 1..1000 {
        let name = if n == 1 {
            name.to_string()
        } else {
            format!("{name}.{n}")
        };
        // Whoever makes this file has the name.
        let note = info.join(format!("{name}.trashinfo"));
        let mut open = match std::fs::File::create_new(&note) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let to = files.join(&name);
        let text = format!("[Trash Info]\nPath={from}\nDeletionDate={}\n", &now[..19]);
        let done = open
            .write_all(text.as_bytes())
            .and_then(|()| match to.exists() {
                true => Err(ErrorKind::AlreadyExists.into()),
                false => std::fs::rename(path, &to),
            });
        let Err(e) = done else {
            return Ok(Put::In(Some(to)));
        };
        let _ = std::fs::remove_file(&note);
        match e.kind() {
            ErrorKind::AlreadyExists => continue,
            ErrorKind::CrossesDevices => return Ok(Put::NoBin),
            _ => return Err(e),
        }
    }
    Err(Error::other(
        "too many files with this name are in the trash",
    ))
}

#[cfg(any(target_os = "linux", test))]
fn coded(b: u8) -> String {
    match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'.' | b'_' | b'-' | b'~' => {
            char::from(b).into()
        }
        _ => format!("%{b:02X}"),
    }
}

#[cfg(any(target_os = "linux", test))]
fn info_of(inside: &Path) -> Option<PathBuf> {
    let name = inside.file_name()?.to_str()?;
    Some(
        inside
            .parent()?
            .parent()?
            .join("info")
            .join(format!("{name}.trashinfo")),
    )
}

#[cfg(test)]
#[test]
fn the_trash_of_a_linux_desktop() {
    let tmp = tempfile::tempdir().unwrap();
    let (trash, file) = (tmp.path().join("Trash"), tmp.path().join("a é.txt"));
    let mut went = vec![];
    for n in 1..=2 {
        std::fs::write(&file, n.to_string()).unwrap();
        let Put::In(Some(to)) = trash_in(&trash, &file).unwrap() else {
            panic!()
        };
        assert!(!file.exists());
        assert_eq!(std::fs::read_to_string(&to).unwrap(), n.to_string());
        let info = std::fs::read_to_string(info_of(&to).unwrap()).unwrap();
        assert!(
            info.starts_with("[Trash Info]\nPath=") && info.contains("/a%20%C3%A9.txt\n")
                || cfg!(windows),
            "{info}"
        );
        went.push(to);
    }
    assert_ne!(went[0], went[1]);
    assert!(trash_in(&trash, &tmp.path().join("gone")).is_err());
    assert_eq!(std::fs::read_dir(trash.join("info")).unwrap().count(), 2);
}
