//! What a file is that the user adds to a message, and what the agent can use of it. The reading itself is done by this same
//! program, started once more for one file (`--read-file`): that one ends when it takes too long or too much memory,
//! so a file that was made to do harm can't take the engine along.

use crate::{files, problem};
use documents::{Made, Order, Sort, State};
use protocol::{FileKind, FileLook, LookState, Password, Problem};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub const READ: &str = "--read-file";
/// The reader stops by itself after 20 seconds and gives what it has. This is for one that hangs.
const LIMIT: Duration = Duration::from_secs(40);
/// The largest photo of a phone and a PDF of 200 MB stay under it.
const MEMORY: usize = 1 << 30;

/// The whole of the second program: one order in, one answer out. Nothing of it is written in a log, because there can be
/// text of the file or a password in it.
pub fn read_one() -> ! {
    std::panic::set_hook(Box::new(|_| {}));
    #[cfg(target_os = "linux")]
    if !limits::restrict_reader() {
        std::process::exit(1);
    }
    let mut order = String::new();
    let made = std::io::stdin()
        .read_to_string(&mut order)
        .ok()
        .and_then(|_| serde_json::from_str::<Order>(&order).ok())
        .and_then(|o| serde_json::to_string(&documents::hand(&o)).ok());
    print!("{}", made.unwrap_or_default());
    std::process::exit(0)
}

pub fn look(data: &Path, file: &str, password: Option<Password>) -> Result<FileLook, Problem> {
    if let Some(known) = files::looked(data, file) {
        return Ok(known);
    }
    let path = Path::new(file);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let sort = documents::sort(&name);
    let mut look = FileLook {
        kind: match sort {
            Some(Sort::Word) => FileKind::Word,
            Some(Sort::Sheets) => FileKind::Sheets,
            Some(Sort::Slides) => FileKind::Slides,
            Some(Sort::Pdf) => FileKind::Pdf,
            Some(Sort::Csv) => FileKind::Table,
            Some(Sort::Photo) => FileKind::Photo,
            None => FileKind::Other,
        },
        state: LookState::Ready,
        name: name.clone().into_owned(),
        size: None,
        count: None,
        give: file.into(),
        from: file.into(),
        line: None,
    };
    let no = |mut look: FileLook, line: &str| {
        look.state = LookState::Unread;
        look.line = Some(line.into());
        Ok(look)
    };
    match std::fs::metadata(path) {
        Ok(m) if m.is_dir() => return Ok(look),
        Ok(m) => look.size = Some(m.len()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return no(look, "This file isn’t there anymore.");
        }
        Err(_) => return no(look, "Windows doesn’t let Savrion open this file."),
    }
    if let Some(line) = documents::cannot(&name) {
        return no(look, line);
    }
    if sort.is_none() {
        look.line = reaches(path).map(Into::into);
        return Ok(look);
    }

    let (dir, own) = files::place_for(data, path)
        .map_err(|e| problem("Savrion can't save a file.", Some(e.to_string())))?;
    let order = Order {
        file: path.into(),
        into: dir.clone(),
        name: files::safe_name(&name),
        password: password.map(|p| p.0),
    };
    let made = read(&order);
    let given = made.as_ref().and_then(|m| m.made.as_ref());
    // Only what was made, so a folder that the user's message needs never goes.
    if given.is_none() && own {
        let _ = std::fs::remove_dir_all(&dir);
    }
    let Some(made) = made else {
        return no(
            look,
            "Can’t be read: it takes too long or too much memory. The agent only gets its name and place.",
        );
    };
    look.state = match made.state {
        State::Ready => LookState::Ready,
        State::Locked => LookState::Locked,
        State::Wrong => LookState::WrongPassword,
        State::Unread => LookState::Unread,
    };
    (look.count, look.line) = (made.count, made.line);
    if let Some(name) = made.made {
        look.give = dir.join(name).to_string_lossy().into_owned();
        files::keep_look(&dir, &look);
    }
    Ok(look)
}

/// What an agent gets of a file that Savrion makes nothing of, when that is less than you would think. Claude and the agents
/// over ACP get text and pictures (`attached` in crates/agents/src/chat.rs), Codex gets pictures (`is_picture` in codex.rs).
/// Of everything else each of them only gets the name and the place. None: text, or a picture they can see.
fn reaches(path: &Path) -> Option<&'static str> {
    const NAMED: &str = "The agent gets its name and place, not what is in it.";
    /// Known by their name, so that a film that is only online isn't downloaded for this.
    const CLOSED: &[&str] = &[
        "mp4", "m4v", "mov", "webm", "mkv", "avi", "wmv", "mp3", "wav", "m4a", "aac", "ogg",
        "opus", "flac", "wma", "zip", "7z", "rar", "gz", "tar", "bmp", "avif", "tif", "tiff",
        "epub",
    ];
    let end = path.extension().and_then(|e| e.to_str());
    match end.unwrap_or_default().to_ascii_lowercase().as_str() {
        "svg" => return Some("The agent reads it as text, not as a picture."),
        "png" | "jpg" | "jpeg" | "gif" | "webp" => return None,
        end if CLOSED.contains(&end) => return Some(NAMED),
        _ => {}
    }
    let mut start = Vec::with_capacity(8192);
    let file = std::fs::File::open(path).ok()?;
    file.take(8192).read_to_end(&mut start).ok()?;
    // Text in UTF-16 has zeros too, but it begins with its mark.
    let text =
        !start.contains(&0) || start.starts_with(&[0xff, 0xfe]) || start.starts_with(&[0xfe, 0xff]);
    (!text).then_some(NAMED)
}

/// Two at a time: each can take a lot of memory, and someone can drop fifty files at once.
static PLACES: (Mutex<u32>, Condvar) = (Mutex::new(2), Condvar::new());

struct Place;
impl Place {
    fn wait() -> Place {
        let mut free = PLACES.0.lock().unwrap_or_else(|e| e.into_inner());
        while *free == 0 {
            free = PLACES.1.wait(free).unwrap_or_else(|e| e.into_inner());
        }
        *free -= 1;
        Place
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        *PLACES.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        PLACES.1.notify_one();
    }
}

/// None: it crashed or had to be ended.
fn read(order: &Order) -> Option<Made> {
    let _place = Place::wait();
    let me: PathBuf = std::env::current_exe().ok()?;
    let mut child = crate::hidden::command(me)
        .arg(READ)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // It reads nothing before it has its order, so the limits are there first.
    #[cfg(windows)]
    let Some(_limits) = limits::on(&child) else {
        end(&mut child);
        return None;
    };
    let sent = serde_json::to_vec(order).ok();
    let to = child.stdin.take();
    let said = to.zip(sent).map(|(mut to, text)| to.write_all(&text));
    if !matches!(said, Some(Ok(()))) {
        end(&mut child);
        return None;
    }
    let mut from = child.stdout.take()?;
    let reads = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = (&mut from).take(1 << 20).read_to_string(&mut text);
        text
    });
    let until = Instant::now() + LIMIT;
    while !matches!(child.try_wait(), Ok(Some(_))) {
        #[cfg(target_os = "macos")]
        if !limits::within_memory(&child) {
            end(&mut child);
            break;
        }
        if Instant::now() > until {
            end(&mut child);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    serde_json::from_str(&reads.join().ok()?).ok()
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(windows)]
mod limits {
    use std::mem::{size_of_val, zeroed};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::Child;
    use std::ptr::{addr_of, null};
    use windows_sys::Win32::System::JobObjects::*;

    /// This much memory, no other programs, and it ends with the engine. Counts as long as this is kept.
    pub fn on(child: &Child) -> Option<OwnedHandle> {
        // SAFETY: plain calls with values that live long enough. The handle is closed once, by what is given back.
        unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return None;
            }
            let owned = OwnedHandle::from_raw_handle(job);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                | JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = 1;
            limits.ProcessMemoryLimit = super::MEMORY;
            let (data, size) = (addr_of!(limits).cast(), size_of_val(&limits) as u32);
            let set = SetInformationJobObject(job, JobObjectExtendedLimitInformation, data, size);
            (set != 0 && AssignProcessToJobObject(job, child.as_raw_handle()) != 0).then_some(owned)
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod limits {
    #[cfg(target_os = "linux")]
    pub fn restrict_reader() -> bool {
        // An allocation failure can abort the reader. A core dump could contain a password.
        let none = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        let mut space = none;
        // SAFETY: the limits are local to this reader. Both structures live through each call.
        unsafe {
            if libc::setrlimit(libc::RLIMIT_CORE, &none) != 0
                || libc::getrlimit(libc::RLIMIT_AS, &mut space) != 0
            {
                return false;
            }
            space.rlim_max = space.rlim_max.min(super::MEMORY as libc::rlim_t);
            space.rlim_cur = space.rlim_cur.min(space.rlim_max);
            libc::setrlimit(libc::RLIMIT_AS, &space) == 0
        }
    }

    /// macOS reserves large address ranges. Check resident bytes on each wait for this child.
    /// This can overshoot between checks, unlike the job limit on Windows.
    #[cfg(target_os = "macos")]
    pub fn within_memory(child: &std::process::Child) -> bool {
        let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
        let size = std::mem::size_of_val(&info) as libc::c_int;
        // SAFETY: the buffer matches PROC_PIDTASKINFO and is read only after a complete fill.
        unsafe {
            let got = libc::proc_pidinfo(
                child.id() as libc::pid_t,
                libc::PROC_PIDTASKINFO,
                0,
                info.as_mut_ptr().cast(),
                size,
            );
            got == size && info.assume_init().pti_resident_size <= super::MEMORY as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_when_only_the_name_reaches_the_agent() {
        let d = tempfile::tempdir().unwrap();
        let line = |name: &str, bytes: &[u8]| {
            let file = d.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            let seen = look(d.path(), file.to_str().unwrap(), None).unwrap();
            // It still goes along, so nothing waits for you.
            assert!(matches!(seen.state, LookState::Ready), "{name}");
            seen.line
        };
        let named = Some("The agent gets its name and place, not what is in it.".to_owned());
        for name in [
            "a.mp3", "b.MP4", "c.zip", "d.bmp", "e.avif", "f.tiff", "g.epub", "h.sqlite", "tool",
        ] {
            assert_eq!(line(name, b"\x01\0\x02"), named, "{name}");
        }
        // What an agent simply reads or sees has no line: text, code, letters that are text, and text from old programs.
        for name in [
            "a.txt",
            "b.rs",
            "c.rtf",
            "Makefile",
            "d.unknown",
            "empty.log",
        ] {
            assert_eq!(line(name, b"{\\rtf1 text"), None, "{name}");
        }
        assert_eq!(line("empty.txt", b""), None);
        assert_eq!(line("wide.txt", b"\xff\xfeh\0i\0"), None);
        assert_eq!(line("old.txt", b"caf\xe9"), None);
        for name in ["a.png", "b.JPG", "c.gif", "d.webp"] {
            assert_eq!(line(name, b"\x89PNG\0"), None, "{name}");
        }
        assert_eq!(
            line("logo.svg", b"<svg/>").as_deref(),
            Some("The agent reads it as text, not as a picture.")
        );
        // A folder keeps no line either.
        assert_eq!(
            look(d.path(), d.path().to_str().unwrap(), None)
                .unwrap()
                .line,
            None
        );
    }
}
