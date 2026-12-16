//! Windows doesn't rename or replace a file that another program has open. A virus scanner, a backup or OneDrive opens
//! every new file for a moment, so one try isn't enough.

use serde::de::DeserializeOwned;
use std::fs::{self, File};
use std::io::{ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// How long such a program usually has a file open at most.
const MOMENT: Duration = Duration::from_secs(2);

/// Like `std::fs::rename`, but waits up to 2 seconds for a program that has one of the two open. The only rename for
/// files of ours.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    rename_for(from, to, MOMENT)
}

/// The same, with a time of your own.
pub fn rename_for(from: impl AsRef<Path>, to: impl AsRef<Path>, most: Duration) -> Result<()> {
    patient(most, || fs::rename(&from, &to))
}

fn patient<T>(most: Duration, mut work: impl FnMut() -> Result<T>) -> Result<T> {
    let began = Instant::now();
    loop {
        match work() {
            Err(e) if in_use(&e) && began.elapsed() < most => std::thread::sleep(Duration::from_millis(20)),
            done => return done,
        }
    }
}

/// Windows also says "access denied" when a file is open, or one in the folder.
fn in_use(e: &std::io::Error) -> bool {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    const USER_MAPPED_FILE: i32 = 1224;
    let busy = [ACCESS_DENIED, SHARING_VIOLATION, LOCK_VIOLATION, USER_MAPPED_FILE];
    cfg!(windows) && e.raw_os_error().is_some_and(|code| busy.contains(&code))
}

/// Files that were there but couldn't be opened. They are put aside before anything is written in their place.
static UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Writes a small file of ours, whole or not at all: first next to it, on the disk, and only then in its place.
/// Without the flush, a power cut can leave the new name with nothing but zeros behind it.
pub fn save(file: &Path, bytes: &[u8]) -> Result<()> {
    // Two at the same moment would write in the same new file.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut unread = UNREAD.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(i) = unread.iter().position(|f| f == file) {
        aside(file)?;
        unread.remove(i);
    }
    drop(unread);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let new = file.with_file_name(name);
    let mut f = patient(MOMENT, || File::create(&new))?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    rename(&new, file)
}

/// Reads what `save` wrote. None: there is nothing, or nobody can read it. Then the file is put aside under another name,
/// so what comes next never writes over what may still be of use.
pub fn load<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let bytes = match patient(MOMENT, || fs::read(file)) {
        Ok(bytes) => bytes,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => return None,
        Err(_) => {
            let mut unread = UNREAD.lock().unwrap_or_else(PoisonError::into_inner);
            if !unread.iter().any(|f| f == file) {
                unread.push(file.into());
            }
            return None;
        }
    };
    match serde_json::from_slice(&bytes) {
        Ok(it) => Some(it),
        Err(_) => {
            if aside(file).is_err() {
                UNREAD.lock().unwrap_or_else(PoisonError::into_inner).push(file.into());
            }
            None
        }
    }
}

/// `rules.json` becomes `rules broken 1765791234567.json`.
fn aside(file: &Path) -> Result<()> {
    let text = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
    let name = format!("{} broken {at}.{}", text(file.file_stem()), text(file.extension()));
    match rename(file, file.with_file_name(name)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> =
            fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    #[cfg(windows)]
    fn held(file: &Path, share: u32, ms: u64) -> std::thread::JoinHandle<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let open = fs::OpenOptions::new().read(true).share_mode(share).open(file).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            drop(open);
        })
    }

    #[cfg(windows)]
    #[test]
    fn a_rename_waits_for_a_file_and_for_a_folder_and_not_for_ever() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        fs::create_dir(&from).unwrap();
        fs::write(from.join("a"), "a").unwrap();
        assert!(fs::rename(&from, &to).is_ok() && fs::rename(&to, &from).is_ok());
        let scan = held(&from.join("a"), 7, 300);
        assert!(fs::rename(&from, &to).is_err(), "Windows didn't mind, so this test says nothing");
        rename(&from, &to).unwrap();
        scan.join().unwrap();
        let scan = held(&to.join("a"), 3, 900);
        let began = Instant::now();
        assert!(rename_for(to.join("a"), to.join("b"), Duration::from_millis(200)).is_err());
        assert!(began.elapsed() < Duration::from_millis(800));
        scan.join().unwrap();
        // What isn't there never comes.
        let began = Instant::now();
        assert_eq!(rename(dir.path().join("no"), &from).unwrap_err().kind(), ErrorKind::NotFound);
        assert!(began.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn what_is_saved_comes_back_and_what_is_broken_goes_aside() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("in/rules.json");
        assert_eq!(load::<Vec<u32>>(&file), None);
        save(&file, b"[1,2]").unwrap();
        assert_eq!(load::<Vec<u32>>(&file), Some(vec![1, 2]));
        assert_eq!(names(&dir.path().join("in")), ["rules.json"]);
        // As a power cut can leave it.
        fs::write(&file, [0; 5]).unwrap();
        assert_eq!(load::<Vec<u32>>(&file), None);
        save(&file, b"[3]").unwrap();
        let all = names(&dir.path().join("in"));
        assert!(all.len() == 2 && all[0].starts_with("rules broken ") && all[0].ends_with(".json"), "{all:?}");
        assert_eq!(fs::read(dir.path().join("in").join(&all[0])).unwrap(), [0; 5]);
        assert_eq!(load::<Vec<u32>>(&file), Some(vec![3]));
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_nobody_could_open_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("rules.json");
        save(&file, b"[1]").unwrap();
        let scan = held(&file, 0, 2600);
        assert_eq!(load::<Vec<u32>>(&file), None);
        save(&file, b"[2]").unwrap();
        scan.join().unwrap();
        let old = names(dir.path()).into_iter().find(|n| n.contains("broken")).unwrap();
        assert_eq!(fs::read(dir.path().join(old)).unwrap(), b"[1]");
    }
}
