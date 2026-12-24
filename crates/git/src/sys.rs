//! What differs per system.

use std::fs::{File, OpenOptions};
use std::io::Result;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
mod here {
    use super::*;
    use std::os::windows::{fs::OpenOptionsExt, process::CommandExt};

    const SHARE_READ: u32 = 1;
    const SHARE_DELETE: u32 = 4;
    const DELETE: u32 = 0x0001_0000;
    const SHARING_VIOLATION: i32 = 32;

    /// None: someone else has it.
    pub fn lock(path: &Path) -> Result<Option<File>> {
        match OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(path) {
            Ok(f) => Ok(Some(f)),
            Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// For reading and writing, while no other program can write. Fails when another program has it open for writing, or
    /// doesn't allow others to write, such as Word.
    pub fn open_alone(path: &Path) -> Result<File> {
        OpenOptions::new().read(true).write(true).share_mode(SHARE_READ | SHARE_DELETE).open(path)
    }

    /// If these two names lead to one folder, by the disk and its number there. `C:\x` and `\\localhost\C$\x` can be one, and
    /// Windows never makes the same name of them. False when it can't be said.
    pub fn same_folder(a: &Path, b: &Path) -> bool {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
        };
        // Only asks what it is: nothing of it is read.
        let open = |p: &Path| OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(p).ok();
        let number = |f: &File| {
            let mut is = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: an open file, and a struct that Windows fills in.
            let told = unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut is) } != 0;
            let index = u64::from(is.nFileIndexHigh) << 32 | u64::from(is.nFileIndexLow);
            // Some shares have no numbers, and some disks can't say them this short: then it is 0, or all ones.
            let known = told && is.dwVolumeSerialNumber != 0 && index != 0 && index != u64::MAX;
            known.then_some((is.dwVolumeSerialNumber, index))
        };
        // Both stay open meanwhile, so no number goes to another folder in between.
        let (Some(a), Some(b)) = (open(a), open(b)) else { return false };
        number(&a).is_some_and(|n| number(&b) == Some(n))
    }

    /// If another program keeps Git from replacing this file. Changes nothing.
    pub fn is_held(path: &Path) -> bool {
        OpenOptions::new().access_mode(DELETE).open(path).is_err()
    }

    /// Deletes a file that nobody has open, if it's still the one that `is` knows.
    pub fn remove_alone(path: &Path, is: impl Fn(&std::fs::Metadata) -> bool) -> bool {
        const READ_ATTRIBUTES: u32 = 0x80;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        let open = |flags| {
            let mut how = OpenOptions::new();
            how.access_mode(DELETE | READ_ATTRIBUTES).share_mode(0).custom_flags(flags).open(path)
        };
        // First without the flag, or only looking would delete it.
        let right = open(0).and_then(|f| f.metadata()).is_ok_and(|m| is(&m));
        right && open(DELETE_ON_CLOSE).is_ok()
    }

    /// Gives this thread the lowest priority, for the disk too.
    pub fn after_others() {
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut std::ffi::c_void;
            fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
        }
        const THREAD_MODE_BACKGROUND_BEGIN: i32 = 0x0001_0000;
        // SAFETY: the first always gives a value that counts for this thread, and the second only takes numbers. If it
        // fails, the thread simply keeps its priority.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    }

    /// How much room is left on the disk of this folder. None: it can't be said.
    pub fn free(folder: &Path) -> Option<u64> {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetDiskFreeSpaceExW(folder: *const u16, free: *mut u64, all: *mut u64, total: *mut u64) -> i32;
        }
        let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let (mut free, none) = (0, std::ptr::null_mut());
        // SAFETY: the name ends with a zero, and there is one place to write to. The other two may be null.
        (unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut free, none, none) } != 0).then_some(free)
    }

    /// If this folder is on a drive of another computer, or of the Linux inside Windows. Those have a clock of their own.
    pub fn on_another_computer(folder: &Path) -> bool {
        use std::path::{Component, Prefix};
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        const REMOTE: u32 = 4;
        let Some(Component::Prefix(p)) = folder.components().next() else { return false };
        match p.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
                // SAFETY: the name ends with a zero.
                unsafe { GetDriveTypeW(root.as_ptr()) == REMOTE }
            }
            _ => false,
        }
    }

    pub fn quiet(c: &mut Command) {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }

    /// The `git` on the PATH only starts the real one, which starts helpers of its own. All of them end.
    pub fn end_all(child: &mut std::process::Child) {
        end_tree(child.id());
        let _ = child.kill();
    }

    /// The same for one that another thread waits for. Until that wait is over, nobody else gets its number.
    pub fn end_tree(pid: u32) {
        let root = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), std::path::PathBuf::from);
        let taskkill = root.join(r"System32\taskkill.exe");
        if taskkill.is_file() {
            let _ = super::command(&taskkill).args(["/T", "/F", "/PID", &pid.to_string()]).output();
        }
    }
}

#[cfg(not(windows))]
mod here {
    use super::*;

    /// None: someone else has it.
    pub fn lock(path: &Path) -> Result<Option<File>> {
        let f = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
        match f.try_lock() {
            Ok(()) => Ok(Some(f)),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }

    pub fn open_alone(path: &Path) -> Result<File> {
        OpenOptions::new().read(true).write(true).open(path)
    }

    /// Here one folder has one real name, and that is compared before.
    pub fn same_folder(_: &Path, _: &Path) -> bool {
        false
    }

    pub fn is_held(_: &Path) -> bool {
        false
    }

    pub fn remove_alone(path: &Path, is: impl Fn(&std::fs::Metadata) -> bool) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| is(&m)) && std::fs::remove_file(path).is_ok()
    }

    pub fn after_others() {}

    pub fn free(_: &Path) -> Option<u64> {
        None
    }

    /// If this folder is on a drive of another computer. Those have a clock of their own. Only Linux says it here: on a Mac
    /// the first edit of an agent does.
    pub fn on_another_computer(folder: &Path) -> bool {
        std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|all| super::drive_of_another(&all, folder))
    }

    pub fn quiet(_: &mut Command) {}

    pub fn end_all(child: &mut std::process::Child) {
        end_tree(child.id());
    }

    pub fn end_tree(pid: u32) {
        unsafe extern "C" {
            fn killpg(group: i32, signal: i32) -> i32;
        }
        const SIGTERM: i32 = 15;
        const SIGKILL: i32 = 9;
        let Ok(group) = i32::try_from(pid) else { return };
        if group <= 1 {
            return;
        }
        // SAFETY: Run::start created this group with process_group(0). Its leader is
        // still our unreaped child, so the number cannot refer to an unrelated group.
        // Let Git remove its locks before ending helpers that ignored the request.
        if unsafe { killpg(group, SIGTERM) } == 0 {
            std::thread::sleep(std::time::Duration::from_millis(200));
            unsafe { killpg(group, SIGKILL) };
        }
    }
}

use here::quiet;
pub use here::{
    after_others, end_all, end_tree, free, is_held, lock, on_another_computer, open_alone, remove_alone, same_folder,
};

/// `all`: the list of drives that Linux gives.
#[cfg(not(windows))]
fn drive_of_another(all: &str, folder: &Path) -> bool {
    const KINDS: &str = "nfs nfs4 cifs smb3 smbfs 9p ceph afs virtiofs vboxsf fuse.sshfs fuse.rclone";
    // `36 35 98:0 / /mnt/my\040drive rw shared:1 - nfs4 server:/ rw`
    let drives = all.lines().filter_map(|l| {
        let (place, about) = l.split_once(" - ")?;
        let place = place.split(' ').nth(4)?.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\");
        folder.starts_with(&place).then(|| (place.len(), about.split(' ').next().unwrap_or_default().to_string()))
    });
    // The deepest one is where the folder is, and of two at one place the last.
    drives.max_by_key(|d| d.0).is_some_and(|d| KINDS.split(' ').any(|k| k == d.1))
}

#[cfg(all(test, windows))]
#[test]
fn one_folder_with_two_names() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("one"), dir.path().join("two"));
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    assert!(same_folder(&a, &a) && same_folder(&a, &dir.path().join("two/../ONE")));
    assert!(!same_folder(&a, &b) && !same_folder(&a, dir.path()));
    let gone = dir.path().join("gone");
    assert!(!same_folder(&a, &gone) && !same_folder(&gone, &gone));
    // The same folder through the network, where this computer lets itself in.
    let text = a.to_string_lossy().into_owned();
    let far = |p: &Path| std::path::PathBuf::from(format!(r"\\localhost\{}${}", &text[..1], &p.to_string_lossy()[2..]));
    println!("through the network: {}", far(&a).is_dir());
    if far(&a).is_dir() {
        assert!(same_folder(&a, &far(&a)) && !same_folder(&a, &far(&b)));
    }
}

#[cfg(all(test, windows))]
#[test]
fn a_drive_of_another_computer() {
    let is = |folder: &str| on_another_computer(Path::new(folder));
    assert!(is(r"\\server\share\shop") && is(r"\\wsl.localhost\Ubuntu\home\jan") && is(r"\\?\UNC\server\share\shop"));
    assert!(!is(r"C:\Users") && !is(r"\\?\C:\Users") && !is("shop"));
}

#[cfg(all(test, not(windows)))]
#[test]
fn a_drive_of_another_computer() {
    let all = "22 1 8:1 / / rw shared:1 - ext4 /dev/sda1 rw\n\
               40 22 0:50 / /mnt/my\\040drive rw - cifs //server/share rw\n\
               41 40 8:2 / /mnt/my\\040drive/own rw - ext4 /dev/sdb1 rw\n";
    let is = |folder: &str| drive_of_another(all, Path::new(folder));
    assert!(is("/mnt/my drive/shop") && is("/mnt/my drive"));
    assert!(!is("/home/jan/shop") && !is("/mnt/my drive/own/shop") && !is("/mnt/my drive2"));
}

#[cfg(test)]
#[path = "../tests/common/launch.rs"]
mod launch;

/// If a file has the mark of a program. Only a Mac and Linux have one; Windows goes by the name.
pub fn is_program(m: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    return std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    {
        let _ = m;
        false
    }
}

/// Gives a file that mark or takes it away. Whoever may read it may start it, as Git does it.
pub fn set_program(f: &std::fs::File, yes: bool) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let is = f.metadata()?.permissions().mode();
        let new = if yes { is | (is & 0o444) >> 2 } else { is & !0o111 };
        if new != is {
            f.set_permissions(std::fs::Permissions::from_mode(new))?;
        }
    }
    #[cfg(not(unix))]
    let _ = (f, yes);
    Ok(())
}

/// The only place that makes a command. Without the flag in here Windows opens a black window for every `git`, because
/// the engine has no console of its own.
pub fn command(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    quiet(&mut c);
    // For the programs that the user's Git starts itself, such as Git LFS or one that keeps a sign-in.
    computer::equip(&mut c);
    // Unit tests bypass the integration tests' process-wide fixture. A test may
    // still provide its own settings on this command before starting it.
    #[cfg(test)]
    launch::isolate(&mut c, "/dev/null");
    c
}

#[test]
fn git_unit_test_commands_have_private_settings() {
    let c = command(Path::new("git"));
    let setting = |name: &str| c.get_envs().find(|(k, _)| *k == name).and_then(|(_, v)| v);
    assert!(setting("GIT_CONFIG_GLOBAL").is_some_and(|p| !p.is_empty()));
    assert!(setting("GIT_CONFIG_NOSYSTEM").is_some_and(|v| v == "1"));
}
