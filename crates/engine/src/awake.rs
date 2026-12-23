//! Keeps the computer awake while an agent works, or an automation starts soon. Off until the user switches it on, and only
//! on power unless the user wants it on the battery too.
//!
//! It's a power request of this process: nothing in the user's power plan changes, and no admin rights are needed. Windows
//! and macOS end it together with the process, however that ends, so nothing stays behind after a crash. A closed lid, the
//! power button and an empty battery are the system's own, and the system wins.
//!
//! On Linux `systemd-inhibit` holds it for us, for as long as a pipe from us is open. That closes with this process too.

use crate::engine::{Engine, blocking_light, disk};
use crate::hub::lock;
use protocol::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// An automation that starts within this time has to find the computer awake. The screen says it.
const SOON: u64 = 10 * 60_000;
/// Windows counts in minutes before it sleeps, so this is often enough.
const LOOK: Duration = Duration::from_secs(10);

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
struct Chosen {
    on: bool,
    battery: bool,
}

pub struct Keeper {
    file: PathBuf,
    chosen: Mutex<Chosen>,
    /// Some: the computer is kept awake. Dropping it lets go.
    held: Mutex<Option<sys::Request>>,
    wake: Notify,
}

impl Keeper {
    pub fn open(data: &Path) -> Self {
        let file = data.join("awake.json");
        Self {
            chosen: Mutex::new(computer::load(&file).unwrap_or_default()),
            file,
            held: Mutex::default(),
            wake: Notify::new(),
        }
    }

    pub fn show(&self) -> Awake {
        let Chosen { on, battery } = *lock(&self.chosen);
        Awake {
            on,
            battery,
            now: lock(&self.held).is_some(),
            cannot: !sys::can(),
        }
    }

    pub fn set(&self, e: &Engine, on: bool, battery: bool) -> Result<Reply, Problem> {
        let new = Chosen { on, battery };
        computer::save(&self.file, &serde_json::to_vec(&new).map_err(disk)?).map_err(disk)?;
        *lock(&self.chosen) = new;
        self.look(e);
        self.wake.notify_one();
        Ok(Reply::Awake { awake: self.show() })
    }

    /// Holds on or lets go, as it has to be now.
    fn look(&self, e: &Engine) {
        let c = *lock(&self.chosen);
        // A computer that doesn't say what it runs on counts as one on power: it has no battery.
        let power = c.battery || on_battery(e.fake) != Some(true);
        let wanted = c.on && power && needed(e);
        let mut held = lock(&self.held);
        if wanted && held.is_none() {
            *held = sys::Request::new("Savrion: an agent works, or an automation starts soon");
        } else if !wanted {
            held.take();
        }
    }
}

/// An agent that waits for the user isn't working: that can take all night.
fn needed(e: &Engine) -> bool {
    let works = |t: &Task| {
        t.deleted.is_none() && matches!(t.state, TaskState::Starting | TaskState::Working)
    };
    e.hub.any_task(works) || e.auto.soon(SOON as i64)
}

pub async fn run(e: Arc<Engine>) {
    loop {
        let looks = e.clone();
        // Only looks: the engine can end before it's done.
        let _ = blocking_light(move || {
            looks.awake.look(&looks);
            Ok(())
        })
        .await;
        if lock(&e.awake.chosen).on {
            tokio::select! {
                _ = e.awake.wake.notified() => {}
                _ = tokio::time::sleep(if e.fake { LOOK / 50 } else { LOOK }) => {}
            }
        } else {
            e.awake.wake.notified().await;
        }
    }
}

/// None: it doesn't say. For tests, `SAVRION_FAKE_POWER` names a file with `battery` or `power`.
pub fn on_battery(fake: bool) -> Option<bool> {
    if fake {
        let file = std::env::var_os("SAVRION_FAKE_POWER")?;
        return Some(std::fs::read_to_string(file).ok()?.trim() == "battery");
    }
    sys::on_battery()
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Power::{
        GetSystemPowerStatus, PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired,
        PowerSetRequest, SYSTEM_POWER_STATUS,
    };
    use windows_sys::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
    use windows_sys::Win32::System::Threading::{
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
    };

    pub fn can() -> bool {
        true
    }

    pub struct Request(HANDLE);
    // SAFETY: a handle of the system counts in every thread.
    unsafe impl Send for Request {}

    impl Request {
        /// `why` stands in `powercfg /requests`, so everyone can see who does it. The screen may still go off.
        pub fn new(why: &str) -> Option<Self> {
            let mut why: Vec<u16> = why.encode_utf16().chain([0]).collect();
            let context = REASON_CONTEXT {
                Version: POWER_REQUEST_CONTEXT_VERSION,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 {
                    SimpleReasonString: why.as_mut_ptr(),
                },
            };
            // SAFETY: the context and its text live through the call, and the handle is ours alone.
            unsafe {
                let h = PowerCreateRequest(&context);
                if h.is_null() || h == INVALID_HANDLE_VALUE {
                    return None;
                }
                let request = Self(h);
                (PowerSetRequest(h, PowerRequestSystemRequired) != 0).then_some(request)
            }
        }
    }

    impl Drop for Request {
        fn drop(&mut self) {
            // SAFETY: made in `new`, and closed once, here.
            unsafe {
                PowerClearRequest(self.0, PowerRequestSystemRequired);
                CloseHandle(self.0);
            }
        }
    }

    pub fn on_battery() -> Option<bool> {
        // SAFETY: only numbers, filled by the system.
        let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
            return None;
        }
        match s.ACLineStatus {
            0 => Some(true),
            1 => Some(false),
            _ => None,
        }
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use std::ffi::{CStr, CString, c_char, c_void};

    // https://developer.apple.com/documentation/iokit/iopmlib_h and https://developer.apple.com/documentation/iokit/iopowersources_h
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(
            what: *const c_void,
            level: u32,
            name: *const c_void,
            id: *mut u32,
        ) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
        fn IOPSGetTimeRemainingEstimate() -> f64;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            allocator: *const c_void,
            text: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFRelease(it: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    const ON: u32 = 255;
    /// Not on a battery.
    const UNLIMITED: f64 = -2.0;

    pub fn can() -> bool {
        true
    }

    pub struct Request(u32);

    impl Request {
        /// `why` stands in `pmset -g assertions`, so everyone can see who does it. The screen may still go off.
        pub fn new(why: &str) -> Option<Self> {
            const WHAT: &CStr = c"PreventUserIdleSystemSleep";
            let why = CString::new(why).ok()?;
            let mut id = 0;
            // SAFETY: both texts end with a zero, live through their call, and are given back once.
            unsafe {
                let text = |t: &CStr| CFStringCreateWithCString(std::ptr::null(), t.as_ptr(), UTF8);
                let (what, name) = (text(WHAT), text(&why));
                let done = !what.is_null()
                    && !name.is_null()
                    && IOPMAssertionCreateWithName(what, ON, name, &mut id) == 0;
                for it in [what, name].into_iter().filter(|t| !t.is_null()) {
                    CFRelease(it);
                }
                done.then_some(Self(id))
            }
        }
    }

    impl Drop for Request {
        fn drop(&mut self) {
            // SAFETY: made in `new`, and given back once, here.
            unsafe { IOPMAssertionRelease(self.0) };
        }
    }

    pub fn on_battery() -> Option<bool> {
        // SAFETY: a plain call without pointers.
        Some(unsafe { IOPSGetTimeRemainingEstimate() } != UNLIMITED)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    use std::io::{BufRead, BufReader};
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdin, Stdio};
    use std::time::Duration;

    /// The part of systemd that decides about sleep answers at once, if it's there.
    const PATIENCE: Duration = Duration::from_secs(2);

    fn program() -> Option<PathBuf> {
        ["systemd-inhibit", "elogind-inhibit"]
            .iter()
            .find_map(|n| computer::find(n, ["/usr/bin".into(), "/bin".into()]))
    }

    /// Without logind, nothing here decides about sleep.
    pub fn can() -> bool {
        Path::new("/run/systemd/seats").exists() && program().is_some()
    }

    /// It holds on for as long as the pipe to it is open.
    pub struct Request {
        pipe: Option<ChildStdin>,
        child: Child,
    }

    impl Request {
        /// `why` stands in `systemd-inhibit --list`, so everyone can see who does it. The screen may still go off.
        pub fn new(why: &str) -> Option<Self> {
            let program = program()?;
            // A user who isn't signed in at this computer itself, but over the network, may only do the second.
            ["sleep:idle", "idle"]
                .iter()
                .find_map(|what| Self::of(&program, what, why))
        }

        fn of(program: &Path, what: &str, why: &str) -> Option<Self> {
            let mut c = crate::hidden::command(program);
            c.args([&format!("--what={what}"), "--who=Savrion", "--mode=block"])
                .arg(format!("--why={why}"))
                // It only begins once it's held, and ends with our pipe.
                .args(["/bin/sh", "-c", "echo held; exec cat"])
                .current_dir("/")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let mut child = c.spawn().ok()?;
            let (pipe, out) = (child.stdin.take(), child.stdout.take()?);
            let new = Self { pipe, child };
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut line = String::new();
                let _ = BufReader::new(out).read_line(&mut line);
                let _ = tell.send(line.trim() == "held");
            });
            matches!(told.recv_timeout(PATIENCE), Ok(true)).then_some(new)
        }
    }

    impl Drop for Request {
        fn drop(&mut self) {
            drop(self.pipe.take());
            let until = std::time::Instant::now() + Duration::from_millis(500);
            while matches!(self.child.try_wait(), Ok(None)) && std::time::Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    pub fn on_battery() -> Option<bool> {
        of_supplies(Path::new("/sys/class/power_supply"))
    }

    /// Each folder is a battery, a charger or the battery of something else, such as a mouse.
    /// https://docs.kernel.org/power/power_supply_class.html
    pub fn of_supplies(top: &Path) -> Option<bool> {
        let (mut mains, mut batteries) = (vec![], vec![]);
        for one in std::fs::read_dir(top).ok()?.flatten() {
            let read = |name: &str| {
                let text = std::fs::read_to_string(one.path().join(name));
                text.unwrap_or_default().trim().to_string()
            };
            match read("type").as_str() {
                "Battery" if read("scope") != "Device" => batteries.push(read("status")),
                "Mains" | "USB" => mains.push(read("online") != "0"),
                _ => {}
            }
        }
        if mains.contains(&true) {
            return Some(false);
        }
        if batteries.iter().any(|b| b == "Discharging")
            || !mains.is_empty() && !batteries.is_empty()
        {
            return Some(true);
        }
        batteries
            .iter()
            .any(|b| b == "Charging" || b == "Full")
            .then_some(false)
    }
}

/// What macOS lists for this very process.
#[cfg(all(test, target_os = "macos"))]
#[test]
fn macos_knows_the_request() {
    let held = || {
        let said = crate::hidden::command("/usr/bin/pmset")
            .args(["-g", "assertions"])
            .output();
        let said = String::from_utf8_lossy(&said.unwrap().stdout).into_owned();
        let me = format!("pid {}(", std::process::id());
        said.lines().any(|l| {
            l.contains(&me)
                && l.contains("PreventUserIdleSystemSleep")
                && l.contains("Savrion: a test")
        })
    };
    assert!(!held());
    let request =
        sys::Request::new("Savrion: a test").expect("macOS gives it without admin rights");
    assert!(held());
    drop(request);
    assert!(!held());
    assert!(sys::on_battery().is_some());
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use super::sys::{Request, can, of_supplies};
    use std::path::Path;

    /// Only where logind runs. Its list has it for as long as we hold it.
    #[test]
    fn logind_knows_the_request() {
        if !can() {
            eprintln!("Not tried: no logind here.");
            return;
        }
        let why = format!("Savrion: a test of {}", std::process::id());
        let held = || {
            let said = crate::hidden::command("systemd-inhibit")
                .args(["--list", "--no-pager"])
                .output();
            String::from_utf8_lossy(&said.unwrap().stdout).contains("Savrion")
        };
        let Some(request) = Request::new(&why) else {
            eprintln!("Not tried: this session may not ask it.");
            return;
        };
        assert!(held());
        drop(request);
        assert!(!held());
    }

    #[test]
    fn power_or_battery() {
        let one = |top: &Path, name: &str, files: &[(&str, &str)]| {
            std::fs::create_dir(top.join(name)).unwrap();
            for (file, text) in files {
                std::fs::write(top.join(name).join(file), format!("{text}\n")).unwrap();
            }
        };
        let mouse: &[_] = &[
            ("type", "Battery"),
            ("scope", "Device"),
            ("status", "Discharging"),
        ];
        type Case<'a> = (&'a [(&'a str, &'a str)], &'a str, Option<bool>);
        let cases: [Case; 5] = [
            (
                &[("type", "Mains"), ("online", "1")],
                "Discharging",
                Some(false),
            ),
            (
                &[("type", "Mains"), ("online", "0")],
                "Not charging",
                Some(true),
            ),
            (
                &[("type", "USB"), ("online", "0")],
                "Discharging",
                Some(true),
            ),
            (mouse, "Discharging", Some(true)),
            (mouse, "Full", Some(false)),
        ];
        for (first, battery, is) in cases {
            let top = tempfile::tempdir().unwrap();
            one(top.path(), "A", first);
            one(
                top.path(),
                "BAT0",
                &[("type", "Battery"), ("status", battery)],
            );
            assert_eq!(of_supplies(top.path()), is, "{first:?} {battery}");
        }
        // A computer without a battery, but with such a mouse.
        let top = tempfile::tempdir().unwrap();
        one(top.path(), "mouse", mouse);
        assert_eq!(of_supplies(top.path()), None);
        assert_eq!(of_supplies(&top.path().join("gone")), None);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::sys::Request;

    /// Windows says itself whether something keeps it awake. Another program can do that too, so only "yes" is sure.
    #[test]
    fn windows_knows_the_request() {
        use windows_sys::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
        let awake = || {
            let mut state = 0u32;
            // SAFETY: the system writes four bytes in a number of four bytes.
            let done = unsafe {
                CallNtPowerInformation(
                    SystemExecutionState,
                    std::ptr::null(),
                    0,
                    (&raw mut state).cast(),
                    4,
                )
            };
            assert_eq!(done, 0);
            // ES_SYSTEM_REQUIRED
            state & 1 != 0
        };
        let before = awake();
        let held =
            Request::new("Savrion: a test").expect("Windows gives a request without admin rights");
        assert!(awake());
        drop(held);
        // When nothing else did it before, nothing does it now.
        assert!(before || !awake());
    }
}
