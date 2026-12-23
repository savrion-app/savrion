//! New versions of Savrion itself. It asks for the newest version at a calm moment, at most once a day, and when the user clicks.
//! It fetches the setup program in the background, and nothing of it runs before the signature and the sum are right.
//!
//! It's installed when the user says so, after Quit, or by itself once the window has been away in the tray for a while. Never
//! while something works. On Windows setup does the rest, see packaging/setup.nsi: it changes all files in one go or none. On
//! macOS and Linux a helper swaps the new copy in after Savrion is gone, see update/swap.rs. A .deb goes to apt with the
//! user's password, only after a click, see update/deb.rs.
//!
//! The way: `look` (is there one?) -> `fetch` (into `update/`) -> `ready` -> `install` (setup starts, Savrion ends) -> the next
//! start finds its own version and says what is new, or the old one and says that it didn't work.

#[cfg(any(unix, test))]
mod deb;
#[cfg(windows)]
pub mod here;
#[cfg(not(windows))]
#[path = "update/unix.rs"]
pub mod here;
#[cfg(any(windows, test))]
mod mend;
#[cfg(any(not(windows), test))]
mod portable;
pub mod release;
mod source;
#[cfg(any(unix, test))]
mod swap;

#[cfg(unix)]
pub use deb::ROOT;
#[cfg(windows)]
pub use mend::mend;
#[cfg(unix)]
pub use swap::{FINISH, finish};

#[cfg(windows)]
use crate::hidden;
use crate::link::Link;
use crate::quitting::Pending;
use crate::shell;
use here::Miss;
use protocol::{Call, Calm, Outcome, Reply};
use release::Release;
use serde::{Deserialize, Serialize};
use source::Source;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const DAY: u64 = 86_400_000;
/// Without an answer it tries again sooner: nothing was asked yet.
const HOUR: u64 = 3_600_000;
/// How often it looks whether the window is away, before it goes on by itself. See `Source::every`.
const AWAY: u32 = 10;
/// In `update/`: one word from Windows setup, when it changed nothing.
const REFUSED: &str = "refused.txt";
/// How long after its start setup can refuse at once, such as for a folder it doesn't know. As long as Savrion looks that
/// long, it needs no restart to say so.
const EARLY: Duration = Duration::from_secs(if cfg!(windows) { 2 } else { 0 });

/// The words of packaging/setup.nsi (`Tell` and `$Refused`), for behind "because".
fn because(word: &str) -> Option<&'static str> {
    Some(match word {
        "older" => "this computer has a newer version already",
        "windows" => "it needs Windows 10 version 1809 or newer",
        "busy" => "Savrion was still working",
        "locked" => "another program was using Savrion’s files",
        "files" => {
            "the new files couldn’t be written. The disk may be full, or a virus scanner was using them"
        }
        "folder" => {
            "Savrion’s folder has something in it that setup doesn’t know or that another program is using"
        }
        _ => return None,
    })
}

/// Setup ended before Savrion did, so it changed nothing. Looks until `until`, and at least once.
fn gave_up(mut ended: impl FnMut() -> bool, until: Instant) -> bool {
    loop {
        if ended() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct New {
    version: String,
    news: Vec<String>,
}

/// What the page shows.
#[derive(Serialize, Clone, Default)]
pub struct Says {
    /// This Savrion can look for new versions at all.
    can: bool,
    on: bool,
    /// The switch applies now, but writing this choice to disk failed.
    unsaved: bool,
    version: String,
    /// `looking`, `getting`, `waiting` (the user said yes, and something still works) or `installing`.
    doing: Option<&'static str>,
    /// How much of it is here, of 100.
    part: u32,
    ready: Option<New>,
    /// When it looked last, in milliseconds since 1970.
    looked: Option<u64>,
    /// `problem` and `kind` in the JSON.
    #[serde(flatten)]
    problem: Problem,
    /// What works now, or what would end. Only after the user wanted to install.
    calm: Option<Calm>,
    /// This version came just now.
    done: Option<New>,
    /// Installing asks for the computer's password (a .deb), so it happens only when the user clicks.
    admin: bool,
    /// This copy can't replace itself (such as an .rpm): it only tells about a new version. From the start, not only when
    /// one is out, as `Kind::Manual`.
    manual: bool,
}

/// Which problem `problem` describes. The page picks icon, tone and next step from this, not from the words.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// No connection to the list of versions. Only on a check the user asked for.
    Offline,
    /// The list names an installer that isn't there yet. Only on a check the user asked for.
    Pending,
    /// The list of versions itself wasn't there. Only on a check the user asked for.
    Unlisted,
    Broken,
    Unsigned,
    Room,
    Save,
    /// The version tried at the last restart isn't the one that runs.
    Install,
    /// A draft is still saving, a window didn't answer, or typing came in during the restart.
    Drafts,
    Engine,
    /// Savrion is busy quitting.
    Quitting,
    /// The new version is no longer here.
    Gone,
    /// The file on disk no longer matches what was signed.
    Changed,
    /// The installer couldn't be started. The download is still here.
    Start,
    /// This copy wasn't installed. See `Problem::uninstalled`.
    Uninstalled,
    /// A newer version is out, and this copy came from a package (.deb) or lies where it can't be replaced. The user
    /// downloads it.
    Manual,
}

mod problem {
    use super::Kind;
    use serde::Serialize;

    /// `problem` in plain words and its `kind`, set and cleared together. Older pages read only `problem`.
    #[derive(Serialize, Clone, Default, Debug, PartialEq)]
    pub struct Problem {
        problem: Option<String>,
        /// Some whenever `problem` is. Only `uninstalled` may also come alone.
        kind: Option<Kind>,
    }

    impl Problem {
        /// A copy that wasn't installed, while there is a place to look: no failure, so no `problem`.
        /// With `can: false` and no `kind` there is no place to look at all.
        pub fn uninstalled() -> Self {
            Self {
                problem: None,
                kind: Some(Kind::Uninstalled),
            }
        }

        pub fn set(&mut self, why: Option<(Kind, String)>) {
            (self.kind, self.problem) = why.map_or((None, None), |(k, t)| (Some(k), Some(t)));
        }

        pub fn fail(&mut self, kind: Kind, text: impl Into<String>) {
            self.set(Some((kind, text.into())));
        }

        pub fn clear(&mut self) {
            self.set(None);
        }

        #[cfg(test)]
        pub fn text(&self) -> Option<&str> {
            self.problem.as_deref()
        }

        #[cfg(test)]
        pub fn kind(&self) -> Option<Kind> {
            self.kind
        }
    }
}
use problem::Problem;

/// In `update/state.json`.
#[derive(Serialize, Deserialize, Default)]
struct Kept {
    #[serde(default)]
    off: bool,
    /// When it last tried to look, also without finding the list. For the once-a-day limit.
    looked: Option<u64>,
    /// When it last read the list of versions. Only this is shown: without the list nothing was found or not found.
    #[serde(default)]
    seen: Option<u64>,
    tried: Option<Tried>,
    done: Option<New>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Tried {
    at: u64,
    new: New,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Do {
    State,
    Look,
    On {
        on: bool,
    },
    /// `anyway`: the user agreed that programs of an agent end.
    Install {
        anyway: bool,
    },
    /// Doesn't wait anymore.
    Cancel,
    /// The user saw what is new.
    Seen,
    /// The answer to `updates-typed`. `any`: text that isn't sent stands in a box. `now`: somebody types.
    Typed {
        probe: u32,
        any: bool,
        now: bool,
        /// A draft or attachment is not safe to restore yet.
        #[serde(default)]
        saving: bool,
    },
}

#[derive(Default)]
struct Inner {
    kept: Kept,
    says: Says,
    ready: Option<(Release, PathBuf)>,
    /// The next time it may try without an answer from the internet.
    not_before: u64,
    typed: Typing,
    /// Cancel invalidates checks already in flight, even if the user asks again.
    round: u64,
}

#[derive(Default)]
struct Typing {
    probe: u32,
    pending: BTreeSet<String>,
    drafts: Drafts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Drafts {
    any: bool,
    now: bool,
    saving: bool,
}

impl Typing {
    fn ask(&mut self, pending: BTreeSet<String>) -> u32 {
        self.probe = self.probe.wrapping_add(1);
        self.pending = pending;
        self.drafts = Drafts::default();
        self.probe
    }

    fn reply(&mut self, probe: u32, label: &str, any: bool, now: bool, saving: bool) {
        if probe == self.probe && self.pending.remove(label) {
            self.drafts.any |= any;
            self.drafts.now |= now;
            self.drafts.saving |= saving;
        }
    }

    fn result(&self, probe: u32) -> Option<Drafts> {
        (self.probe == probe && self.pending.is_empty()).then_some(self.drafts)
    }
}

// Explicit quit allows stored, unsent drafts. A missing reply or a write still
// pending in even one window means we cannot yet leave safely.
fn saved_for_explicit_quit(drafts: Option<Drafts>) -> bool {
    drafts.is_some_and(|d| !d.saving)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuitDrafts {
    Saved,
    Saving,
    Unknown,
    NoWindows,
}

fn quit_drafts(no_windows: bool, result: Option<Drafts>) -> QuitDrafts {
    if no_windows {
        QuitDrafts::NoWindows
    } else if saved_for_explicit_quit(result) {
        QuitDrafts::Saved
    } else if result.is_some() {
        QuitDrafts::Saving
    } else {
        QuitDrafts::Unknown
    }
}

#[derive(Clone, Copy)]
enum Restart {
    Click(bool, u64),
    Delayed(u64),
    Quiet,
}

impl Restart {
    fn can_exit(self, drafts: Option<Drafts>) -> bool {
        drafts.is_some_and(|d| {
            !d.saving
                && match self {
                    Self::Click(..) => true,
                    Self::Delayed(_) => !d.now,
                    Self::Quiet => !d.now && !d.any,
                }
        })
    }

    fn stop_call(self) -> Call {
        match self {
            Self::Click(true, _) => Call::EngineStop {},
            _ => Call::EngineStopForUpdate {},
        }
    }
}

fn stopped(stop: Option<Outcome>) -> Result<(), Option<Calm>> {
    match stop {
        Some(Outcome::Ok(Reply::Done)) => Ok(()),
        Some(Outcome::Ok(Reply::Calm { calm })) => Err(Some(calm)),
        _ => Err(None),
    }
}

/// Whether the list of versions was there.
#[derive(Debug, Clone, PartialEq)]
enum Listed {
    Yes,
    No,
    /// It names this newer version, which the user installs by hand.
    Manual(String),
}

impl Inner {
    /// What a finished check shows. True when it must be saved.
    fn checked(&mut self, end: Result<Listed, Miss>, by_user: bool, stopped: bool) -> bool {
        let save = match &end {
            // A signed list may appear before its installer is available.
            Err(Miss::Away | Miss::Missing) => {
                self.not_before = now() + HOUR;
                false
            }
            _ => {
                self.kept.looked = Some(now());
                if !matches!(end, Ok(Listed::No)) {
                    self.kept.seen = self.kept.looked;
                    self.says.looked = self.kept.seen;
                }
                true
            }
        };
        self.says.problem.set(match end {
            Ok(Listed::Yes) => None,
            // Also after a check of its own: nothing else would tell.
            Ok(Listed::Manual(v)) => Some((Kind::Manual, format!("Savrion {v} is out. This copy can’t replace itself, so download the new version from GitHub and install it."))),
            Ok(Listed::No) | Err(_) if stopped => None,
            // Being without internet is nothing to worry about, unless somebody waits for it.
            Ok(Listed::No) | Err(Miss::Away | Miss::Missing) if !by_user => None,
            // Without the list Savrion can't tell whether this version is the newest.
            Ok(Listed::No) => Some((Kind::Unlisted, "Savrion couldn’t check for updates right now. Try again later.".into())),
            Err(Miss::Away) => Some((Kind::Offline, "There is no connection to the list of versions now. Savrion tries it again later.".into())),
            Err(Miss::Missing) => Some((Kind::Pending, "The installer isn’t available yet. Savrion will try again later.".into())),
            Err(Miss::Broken) => Some((Kind::Broken, "The new version didn’t come in whole, so it was thrown away. Savrion tries it again tomorrow.".into())),
            Err(Miss::Wrong) => Some((Kind::Unsigned, "What came in wasn’t signed by the makers of Savrion, so it was thrown away. Nothing of it ran.".into())),
            Err(Miss::Kept(e)) if e.kind() == io::ErrorKind::StorageFull => Some((Kind::Room, "There is not enough room on this disk for the new version.".into())),
            Err(Miss::Kept(e)) => Some((Kind::Save, format!("The new version couldn’t be saved: {e}"))),
        });
        save
    }

    /// A quit question is open, or quitting checks the drafts. A click must
    /// still show something. A waiting restart tries again by itself.
    fn quitting(&mut self, request: Restart) {
        if matches!(request, Restart::Click(..)) {
            self.says.problem.fail(
                Kind::Quitting,
                "Savrion is busy quitting. Finish or cancel that first, then try the update again.",
            );
        }
    }

    /// The version tried at the last start isn't the one that runs. `why`: from [`because`], when setup said it.
    fn not_installed(&mut self, version: &str, why: Option<&str>) {
        // ui/src/updates.ts reads the reason between these words.
        let why = why.map(|w| format!(", because {w}")).unwrap_or_default();
        let text = format!(
            "Savrion {version} couldn’t be installed{why}. You still have {}, and nothing changed.",
            self.says.version
        );
        self.says.problem.fail(Kind::Install, text);
    }

    fn refused(&mut self, request: Restart, calm: Option<Calm>) {
        // Only a user request can turn into an explicit delayed restart.
        self.says.doing =
            (calm.is_none() && !matches!(request, Restart::Quiet)).then_some("waiting");
        self.says.calm = calm;
        self.kept.tried = None;
    }

    fn cancel(&mut self) {
        if self.says.doing == Some("waiting") {
            self.round = self.round.wrapping_add(1);
            self.says.doing = None;
        }
        self.says.calm = None;
    }

    /// Validate the request and claim the restart under the same lock as Cancel.
    fn prepare(&mut self, request: Restart, calm: Option<Calm>, drafts: Option<Drafts>) -> bool {
        let valid = match request {
            Restart::Delayed(round) => self.round == round && self.says.doing == Some("waiting"),
            Restart::Quiet => self.says.on && self.says.doing.is_none(),
            Restart::Click(_, round) => self.round == round && self.says.doing.is_none(),
        };
        if !valid {
            return false;
        }
        // A click can override recent typing, but not a missing or incomplete save.
        match drafts {
            None | Some(Drafts { saving: true, .. }) => {
                if matches!(request, Restart::Click(..)) {
                    self.says.problem.fail(
                        Kind::Drafts,
                        if drafts.is_some() {
                            "A draft hasn’t been saved yet. Try again in a moment."
                        } else {
                            "Couldn’t check your drafts. Try again."
                        },
                    );
                }
                return false;
            }
            Some(d) => match request {
                Restart::Quiet if d.any || d.now => return false,
                Restart::Delayed(_) if d.now => {
                    // Typing still delays the restart, but the task may have finished.
                    if calm.is_some() {
                        self.says.calm = calm;
                    }
                    return false;
                }
                Restart::Click(..) => self.says.problem.clear(),
                _ => {}
            },
        }
        let Some(calm) = calm else {
            self.says.doing = None;
            self.says.problem.fail(
                Kind::Engine,
                "Savrion’s engine doesn’t answer, so nothing was installed. Try it again.",
            );
            return false;
        };
        if matches!(request, Restart::Quiet) && calm != Calm::default() {
            return false;
        }
        if !calm.works.is_empty() {
            (self.says.doing, self.says.calm) = (Some("waiting"), Some(calm));
            return false;
        }
        if !matches!(request, Restart::Click(true, _)) && !calm.runs.is_empty() {
            (self.says.doing, self.says.calm) = (None, Some(calm));
            return false;
        }
        (self.says.doing, self.says.calm) = (Some("installing"), None);
        true
    }
}

/// What a restart asks of the rest of Savrion. The tests have a pretend one.
trait Around {
    type Setup: Helper;
    fn calm(&self) -> Option<Calm>;
    fn stop(&self, call: Call) -> Option<Outcome>;
    fn typed(&self) -> Option<Drafts>;
    fn away(&self) -> bool;
    fn show(&self, says: &Says);
    /// Starts setup, hidden. It changes nothing before Savrion is gone.
    fn setup(&self, how: &[&str]) -> Result<Self::Setup, (Kind, String)>;
    fn end(&self);
}

trait Helper {
    fn ended(&mut self) -> bool;
    /// Before it changed anything: it still waits until Savrion is gone.
    fn call_off(&mut self);
}

impl Helper for std::process::Child {
    fn ended(&mut self) -> bool {
        matches!(self.try_wait(), Ok(Some(_)))
    }

    fn call_off(&mut self) {
        let _ = self.kill();
        let _ = self.wait();
    }
}

struct Real<'a>(&'a Updates, &'a AppHandle);

impl Around for Real<'_> {
    type Setup = std::process::Child;
    fn calm(&self) -> Option<Calm> {
        calm(self.1)
    }
    fn stop(&self, call: Call) -> Option<Outcome> {
        ask(self.1, call)
    }
    fn typed(&self) -> Option<Drafts> {
        self.0.typed(self.1)
    }
    fn away(&self) -> bool {
        away_from_chats(self.1)
    }
    fn show(&self, says: &Says) {
        let _ = self.1.emit_to("main", "updates", says);
    }
    fn setup(&self, how: &[&str]) -> Result<Self::Setup, (Kind, String)> {
        self.0.setup(how)
    }
    fn end(&self) {
        shell::end(self.1);
    }
}

pub struct Updates {
    source: Option<Source>,
    /// See `manual()`.
    manual: bool,
    /// See `admin()`. Never by itself in the tray, nor after Quit: a password window must not come unasked.
    admin: bool,
    folder: PathBuf,
    inner: Mutex<Inner>,
    /// Somebody clicked: look now.
    wake: Condvar,
    asked: AtomicBool,
    /// What comes in is no longer wanted.
    stop: AtomicBool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn mine() -> release::Version {
    #[cfg(windows)]
    if let Some(v) = std::env::current_exe()
        .ok()
        .and_then(|exe| here::version_of(&exe))
    {
        return v;
    }
    release::version(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

/// The folder of this Savrion, when setup made it. Any other copy is left alone. On macOS and Linux: the bundle, the
/// AppImage or the folder that is replaced (`swap::Install`).
#[cfg(windows)]
fn installed() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_owned();
    folder.join("uninstall.exe").is_file().then_some(folder)
}

#[cfg(unix)]
fn installed() -> Option<PathBuf> {
    match swap::detect()? {
        swap::Install::Deb(exe) => exe.parent().map(Path::to_owned),
        other => other.target().map(Path::to_owned),
    }
}

#[cfg(not(any(windows, unix)))]
fn installed() -> Option<PathBuf> {
    None
}

/// This copy came from a package, or can't be written: it says where a new version is, and installs nothing. A .deb
/// only when pkexec or apt-get is missing, or somebody other than root can change this program.
#[cfg(unix)]
fn manual() -> bool {
    match swap::detect() {
        Some(swap::Install::Package) => true,
        Some(swap::Install::Deb(exe)) => !deb_installs(&exe),
        _ => false,
    }
}

#[cfg(not(unix))]
fn manual() -> bool {
    false
}

/// A .deb that apt installs, after the computer asks for the password.
#[cfg(unix)]
fn admin() -> bool {
    matches!(swap::detect(), Some(swap::Install::Deb(exe)) if deb_installs(&exe))
}

/// pkexec and apt-get are there, and only root can change this program, which becomes root for the update.
#[cfg(unix)]
fn deb_installs(exe: &Path) -> bool {
    deb::tools().is_some() && deb::only_root_writes(exe)
}

/// See update/deb.rs. Only the keys inside this program count here, never those of a test.
#[cfg(unix)]
pub fn install_as_root() -> i32 {
    deb::install_as_root(&source::keys(), mine())
}

#[cfg(not(unix))]
fn admin() -> bool {
    false
}

#[cfg(unix)]
fn from_deb() -> bool {
    matches!(swap::detect(), Some(swap::Install::Deb(_)))
}

#[cfg(not(unix))]
fn from_deb() -> bool {
    false
}

#[cfg(unix)]
fn appimage() -> bool {
    matches!(swap::detect(), Some(swap::Install::AppImage(_)))
}

#[cfg(not(unix))]
fn appimage() -> bool {
    false
}

/// Setup works at this moment, after `install` or `quit`. A start of Savrion then waits for it.
pub fn at_work(data: &Path) -> bool {
    let kept: Option<Kept> = computer::load(&data.join("update/state.json"));
    kept.and_then(|k| k.tried)
        .is_some_and(|t| now().saturating_sub(t.at) < 180_000)
}

impl Updates {
    pub fn new(data: &Path) -> Arc<Updates> {
        Self::of(data, manual(), admin())
    }

    fn of(data: &Path, manual: bool, admin: bool) -> Arc<Updates> {
        let place = source::source(appimage(), from_deb());
        let source = place.clone().filter(|_| manual || installed().is_some());
        let folder = data.join("update");
        let kept: Kept = computer::load(&folder.join("state.json")).unwrap_or_default();
        let (a, b, c) = mine();
        let says = Says {
            can: source.is_some(),
            on: !kept.off,
            version: format!("{a}.{b}.{c}"),
            looked: kept.seen,
            // Only where there is a place to look: a build of its own has nothing to install from.
            problem: if place.is_some() && source.is_none() {
                Problem::uninstalled()
            } else {
                Problem::default()
            },
            admin,
            manual,
            ..Says::default()
        };
        Arc::new(Updates {
            source,
            manual,
            admin,
            folder,
            inner: Mutex::new(Inner {
                kept,
                says,
                ..Inner::default()
            }),
            wake: Condvar::new(),
            asked: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, i: &mut Inner) {
        if let Ok(json) = serde_json::to_vec(&i.kept)
            && computer::save(&self.folder.join("state.json"), &json).is_ok()
        {
            i.says.unsaved = false;
        }
    }

    fn set_on(&self, i: &mut Inner, on: bool) {
        self.stop.store(!on, Ordering::SeqCst);
        (i.kept.off, i.says.on) = (!on, on);
        i.says.unsaved = true;
        self.save(i);
    }

    /// Changes what the page shows, and tells it.
    fn say(&self, app: &AppHandle, change: impl FnOnce(&mut Inner)) -> Says {
        let mut i = self.inner();
        change(&mut i);
        let says = i.says.clone();
        drop(i);
        let _ = app.emit_to("main", "updates", &says);
        says
    }

    /// After a start: did the last one work, and is there one that was fetched before?
    fn first(&self, app: &AppHandle) {
        let found = self.source.as_ref().and_then(|s| self.on_disk(s));
        let why = self.why_refused();
        self.say(app, |i| {
            let me = mine();
            if let Some(t) = i.kept.tried.clone() {
                if release::version(&t.new.version) <= Some(me) {
                    (i.kept.done, i.kept.tried) = (Some(t.new), None);
                    self.save(i);
                } else {
                    i.not_installed(&t.new.version, why);
                }
            }
            i.says.done = i.kept.done.clone();
            match found {
                Some((r, file)) if release::version(&r.version) > Some(me) => put(i, r, file),
                _ => {
                    self.tidy();
                    #[cfg(unix)]
                    if let Some(install) = swap::detect() {
                        swap::tidy(&install);
                    }
                    if i.kept.tried.take().is_some() {
                        self.save(i);
                    }
                }
            }
        });
    }

    /// What setup left, once.
    fn why_refused(&self) -> Option<&'static str> {
        let file = self.folder.join(REFUSED);
        let word = fs::read_to_string(&file).ok();
        let _ = fs::remove_file(file);
        because(word?.trim())
    }

    /// Everything but `state.json` can go.
    fn tidy(&self) {
        for f in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            if f.file_name() != "state.json" {
                let _ = fs::remove_file(f.path());
            }
        }
    }

    /// One that was fetched earlier. Its signature and its sum are looked at again.
    fn on_disk(&self, source: &Source) -> Option<(Release, PathBuf)> {
        let list = fs::read(self.folder.join("ready.txt")).ok()?;
        let r = release::read(&list, source.platform, &source.keys, here::signed)?;
        let file = self.folder.join(&r.file);
        whole(&r, &file)?;
        Some((r, file))
    }

    fn run(self: &Arc<Self>, app: &AppHandle) {
        let Some(source) = self.source.clone() else {
            return;
        };
        self.first(app);
        let mut away = 0;
        // Not in the busy first moments.
        for round in 0u64.. {
            let i = self.inner();
            let waits = i.says.doing == Some("waiting");
            let rest = if waits {
                source.every.min(Duration::from_secs(3))
            } else {
                source.every
            };
            let clicked = |_: &mut Inner| !self.asked.load(Ordering::SeqCst);
            drop(self.wake.wait_timeout_while(i, rest, clicked));
            let asked = self.asked.swap(false, Ordering::SeqCst);

            away = if !away_from_chats(app) { 0 } else { away + 1 };

            let (due, ready, fresh, waits) = {
                let i = self.inner();
                let t = now();
                // A clock that was put back may not switch this off.
                let old = i.kept.looked.is_none_or(|l| l > t || t - l >= DAY);
                // One that failed waits a day, unless the user clicks.
                let fresh = i
                    .kept
                    .tried
                    .as_ref()
                    .is_none_or(|l| l.at > t || t - l.at >= DAY);
                (
                    i.says.on && old && t >= i.not_before && i.says.doing.is_none(),
                    i.ready.is_some(),
                    fresh && i.says.on,
                    (i.says.doing == Some("waiting")).then_some(i.round),
                )
            };
            if asked || (due && round > 1 && calm(app).is_some_and(|c| c.works.is_empty())) {
                self.look(app, &source, asked);
            } else if let Some(round) = waits.filter(|_| ready) {
                if calm(app).is_some_and(|c| c.works.is_empty()) {
                    // A finishing agent may have left a website running since the user clicked.
                    self.install(app, Restart::Delayed(round));
                }
            } else if ready && fresh && away >= AWAY && !self.admin {
                let quiet = calm(app).is_some_and(|c| c == Calm::default());
                if quiet {
                    self.install(app, Restart::Quiet);
                }
            }
        }
    }

    /// Wait for every chat. Missing replies or a changed set of windows defer the restart.
    fn typed(&self, app: &AppHandle) -> Option<Drafts> {
        let windows = || {
            app.webview_windows()
                .into_keys()
                .filter(|label| label == "main" || label.starts_with("chat-"))
                .collect::<BTreeSet<_>>()
        };
        let labels = windows();
        if !labels.contains("main") {
            return None;
        }
        let probe = self.inner().typed.ask(labels.clone());
        for label in &labels {
            app.emit_to(label.as_str(), "updates-typed", probe).ok()?;
        }
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(50));
            let result = self.inner().typed.result(probe);
            if let Some(t) = result {
                return (windows() == labels).then_some(t);
            }
        }
        None
    }

    /// Asks which version is the newest, and fetches it when that isn't this one.
    fn look(&self, app: &AppHandle, source: &Source, by_user: bool) {
        self.stop.store(false, Ordering::SeqCst);
        self.say(app, |i| {
            (i.says.doing, i.says.calm) = (Some("looking"), None);
            i.says.problem.clear();
        });
        let end = self.newest(app, source);
        self.say(app, |i| {
            i.says.doing = None;
            if i.checked(end, by_user, self.stop.load(Ordering::SeqCst)) {
                self.save(i);
            }
        });
    }

    fn newest(&self, app: &AppHandle, source: &Source) -> Result<Listed, Miss> {
        let mut list = vec![];
        let result = here::get(&format!("{}{}", source.at, source.list()), |part| {
            list.extend(part);
            if list.len() > 1 << 16 {
                Err(io::ErrorKind::InvalidData.into())
            } else {
                Ok(())
            }
        });
        match result {
            Ok(()) => {}
            // A missing list means no release, or that it moved. An empty or invalid list still fails verification.
            Err(Miss::Missing) => return Ok(Listed::No),
            Err(Miss::Kept(_)) => return Err(Miss::Wrong),
            Err(other) => return Err(other),
        }
        let r =
            release::read(&list, source.platform, &source.keys, here::signed).ok_or(Miss::Wrong)?;
        let version = release::version(&r.version);
        let better = version > Some(mine())
            && self
                .inner()
                .ready
                .as_ref()
                .is_none_or(|(old, _)| version > release::version(&old.version));
        if !better {
            return Ok(Listed::Yes);
        }
        if self.manual {
            return Ok(Listed::Manual(r.version));
        }
        self.say(app, |i| (i.says.doing, i.says.part) = (Some("getting"), 0));
        fs::create_dir_all(&self.folder).map_err(Miss::Kept)?;
        if short_on_space(&self.folder, installed().as_deref(), r.size, here::free) {
            return Err(Miss::Kept(io::ErrorKind::StorageFull.into()));
        }
        let part = self.folder.join("coming.part");
        let got = self.fetch(app, source, &r, &part);
        if let Err(e) = got {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
        // The old one is no longer offered before its files go.
        self.inner().ready = None;
        self.say(app, |i| i.says.ready = None);
        let file = self.folder.join(&r.file);
        computer::rename(&part, &file).map_err(Miss::Kept)?;
        computer::save(&self.folder.join("ready.txt"), &list).map_err(Miss::Kept)?;
        // What others on this computer could have changed on the way doesn't count: it's read once more.
        whole(&r, &file).ok_or(Miss::Wrong)?;
        self.say(app, |i| put(i, r, file));
        Ok(Listed::Yes)
    }

    fn fetch(
        &self,
        app: &AppHandle,
        source: &Source,
        r: &Release,
        part: &Path,
    ) -> Result<(), Miss> {
        let mut to = File::create(part).map_err(Miss::Kept)?;
        let mut sum = here::Sum::new().ok_or(Miss::Broken)?;
        let (mut came, mut told) = (0u64, 0);
        here::get(&format!("{}{}", source.at, r.file), |bytes| {
            came += bytes.len() as u64;
            if came > r.size || self.stop.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            sum.add(bytes);
            to.write_all(bytes)?;
            let percent = (came * 100 / r.size.max(1)) as u32;
            if percent >= told + 5 {
                told = percent;
                self.say(app, |i| i.says.part = percent);
            }
            Ok(())
        })
        .map_err(|m| match m {
            Miss::Kept(e) if e.kind() == io::ErrorKind::Interrupted => Miss::Broken,
            // It began, so there is internet.
            Miss::Away => Miss::Broken,
            m => m,
        })?;
        to.sync_all().map_err(Miss::Kept)?;
        let sum = sum.done().ok_or(Miss::Broken)?;
        // Too short: it broke off. Whole but different: it isn't what was signed.
        if came != r.size {
            Err(Miss::Broken)
        } else if here::hex(&sum) != r.sha256 {
            Err(Miss::Wrong)
        } else {
            Ok(())
        }
    }

    fn install(&self, app: &AppHandle, request: Restart) {
        self.restart(&Real(self, app), &crate::quitting::QUITTING, request);
    }

    /// `Restart::Quiet`: the window was away, and stays away.
    /// While `gate` is taken nobody can quit, and the window doesn't start its engine again. Without that it starts one of this
    /// version between the end of the engine and its own, and the new version would find that one. Every way back lets go of it.
    fn restart(&self, around: &impl Around, gate: &Pending, request: Restart) {
        let say = |change: &mut dyn FnMut(&mut Inner)| {
            let mut i = self.inner();
            change(&mut i);
            let says = i.says.clone();
            drop(i);
            around.show(&says);
        };
        let calm = around.calm();
        let Some(claim) = gate.claim() else {
            return say(&mut |i| i.quitting(request));
        };
        // Ask after the engine replies, as close as possible to the restart decision.
        let drafts = around.typed();
        let quiet = matches!(request, Restart::Quiet);
        if quiet && !around.away() {
            return;
        }
        let mut start = false;
        say(&mut |i| start = i.prepare(request, calm.clone(), drafts));
        if !start {
            return;
        }
        let mut setup = match around.setup(&["/R", if quiet { "/TRAY" } else { "" }]) {
            Ok(setup) => setup,
            Err((kind, why)) => {
                return say(&mut |i| {
                    i.says.doing = None;
                    i.says.problem.fail(kind, why.clone());
                });
            }
        };
        let early = Instant::now() + EARLY;
        // Setup waits until this window is gone. The engine has the last word: something may have begun just now.
        if let Err(calm) = stopped(around.stop(request.stop_call())) {
            setup.call_off();
            return say(&mut |i| {
                i.refused(request, calm.clone());
                self.save(i);
            });
        }
        // Setup already refused, so nobody would open Savrion again. This one goes on.
        if gave_up(|| setup.ended(), early) {
            let why = self.why_refused();
            return say(&mut |i| {
                (i.says.doing, i.says.calm) = (None, None);
                // It stays the one that was tried, so Savrion doesn't try it again by itself today.
                if let Some(t) = i.kept.tried.clone() {
                    i.not_installed(&t.new.version, why);
                }
            });
        }
        // A paste, storage failure or fresh typing may have arrived while the
        // engine was stopping. The installer is still waiting for this process.
        if !request.can_exit(around.typed()) || (quiet && (!around.away() || !self.inner().says.on))
        {
            setup.call_off();
            return say(&mut |i| {
                i.kept.tried = None;
                i.says.doing = matches!(request, Restart::Delayed(_)).then_some("waiting");
                if matches!(request, Restart::Click(..)) {
                    i.says.problem.fail(
                        Kind::Drafts,
                        "Check your drafts before trying the update again.",
                    );
                }
                self.save(i);
            });
        }
        // No reconnect between requesting exit and the native event loop ending.
        std::mem::forget(claim);
        around.end();
    }

    /// Starts setup, hidden. It changes nothing before Savrion is gone.
    fn setup(&self, how: &[&str]) -> Result<std::process::Child, (Kind, String)> {
        self.setup_with(installed(), how, start)
    }

    /// `folder`: where this copy was installed. `start`: starts the installer.
    fn setup_with(
        &self,
        folder: Option<PathBuf>,
        how: &[&str],
        start: impl FnOnce(&Path, &Path, &[&str]) -> io::Result<std::process::Child>,
    ) -> Result<std::process::Child, (Kind, String)> {
        let why = |kind, text: &str| (kind, text.to_owned());
        let (r, file) = self
            .inner()
            .ready
            .clone()
            .ok_or_else(|| why(Kind::Gone, "There is no new version anymore."))?;
        let folder = folder.ok_or_else(|| {
            why(
                Kind::Uninstalled,
                "This copy of Savrion wasn’t installed, so it can’t be updated.",
            )
        })?;
        // Nobody can change it anymore between this look and its start.
        let Some(held) = whole(&r, &file) else {
            let mut i = self.inner();
            (i.ready, i.says.ready) = (None, None);
            i.kept.looked = None;
            self.save(&mut i);
            self.tidy();
            return Err(why(
                Kind::Changed,
                "The new version on this disk was changed, so it was thrown away. Nothing of it ran.",
            ));
        };
        let mut i = self.inner();
        i.kept.tried = Some(Tried {
            at: now(),
            new: New {
                version: r.version.clone(),
                news: r.news.clone(),
            },
        });
        self.save(&mut i);
        // Of an earlier try.
        let _ = fs::remove_file(self.folder.join(REFUSED));
        let started = start(&file, &folder, how);
        drop(held);
        started.map_err(|e| {
            i.kept.tried = None;
            self.save(&mut i);
            (
                Kind::Start,
                format!("The new version couldn’t be started: {e}"),
            )
        })
    }
}

fn short_on_space(
    download: &Path,
    program: Option<&Path>,
    size: u64,
    free: impl Fn(&Path) -> Option<u64>,
) -> bool {
    // Setup unpacks next to the old programs, possibly on a different drive.
    // Keep the existing allowance and let setup try if free space is unknown.
    let needed = size.saturating_mul(6);
    [Some(download), program]
        .into_iter()
        .flatten()
        .any(|folder| free(folder).is_some_and(|bytes| bytes < needed))
}

/// Not opened for writing by anyone, whole and with the right sum. The file stays held as long as what comes back lives.
fn whole(r: &Release, file: &Path) -> Option<File> {
    #[cfg(windows)]
    let opened = {
        use std::os::windows::fs::OpenOptionsExt;
        const READ: u32 = 1;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(READ)
            .open(file)
    };
    #[cfg(not(windows))]
    let opened = File::open(file);
    let mut held = opened.ok()?;
    let right = held.metadata().ok()?.len() == r.size && here::sum_of(&mut held).ok()? == r.sha256;
    right.then_some(held)
}

fn put(i: &mut Inner, r: Release, file: PathBuf) {
    i.says.ready = Some(New {
        version: r.version.clone(),
        news: r.news.clone(),
    });
    i.ready = Some((r, file));
}

#[cfg(windows)]
fn start(setup: &Path, folder: &Path, how: &[&str]) -> io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    const BREAKAWAY: u32 = 0x0100_0000;
    let command = || {
        let mut c = hidden::command(setup);
        c.args(["/S", "/UPDATE"])
            .args(how.iter().filter(|h| !h.is_empty()));
        // NSIS reads the folder to the end of the line, without quotes.
        let mut to = std::ffi::OsString::from("/D=");
        to.push(folder);
        c.raw_arg(to);
        c.current_dir(setup.parent().unwrap_or(folder));
        c
    };
    // A terminal or editor that started Savrion may end all that it started. See `link::start`.
    command()
        .creation_flags(hidden::NO_TERMINAL | BREAKAWAY)
        .spawn()
        .or_else(|_| command().spawn())
}

#[cfg(unix)]
use swap::start;

#[cfg(not(any(windows, unix)))]
fn start(_: &Path, _: &Path, _: &[&str]) -> io::Result<std::process::Child> {
    Err(io::ErrorKind::Unsupported.into())
}

/// None: there is no engine now, or it doesn't answer.
fn ask(app: &AppHandle, call: Call) -> Option<Outcome> {
    let answer = app.state::<Link>().ask(call);
    tauri::async_runtime::block_on(async move {
        tokio::time::timeout(Duration::from_secs(5), answer)
            .await
            .ok()
            .flatten()
    })
}

fn away_from_chats(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_some_and(|w| matches!(w.is_visible(), Ok(false)))
        && !app.state::<crate::chats::Chats>().any()
}

fn calm(app: &AppHandle) -> Option<Calm> {
    match ask(app, Call::EngineCalm {}) {
        Some(Outcome::Ok(Reply::Calm { calm })) => Some(calm),
        _ => None,
    }
}

/// Run on a blocking worker so every webview can answer the existing draft probe.
pub fn windows_drafts(app: &AppHandle) -> QuitDrafts {
    let result = app.state::<Arc<Updates>>().typed(app);
    // A missing main window alone is not enough. A detached chat may still own a draft.
    quit_drafts(app.webview_windows().is_empty(), result)
}

pub fn begin(app: &AppHandle) {
    let (app, updates) = (app.clone(), app.state::<Arc<Updates>>().inner().clone());
    std::thread::spawn(move || updates.run(&app));
}

/// The user quit Savrion, and nothing works anymore. A good moment, and it starts again when the user does that.
pub fn at_quit(app: &AppHandle) {
    // Permit a headless exit, but do not start an update without a window to confirm its save.
    #[cfg(windows)]
    if app.webview_windows().is_empty() {
        return;
    }
    let updates = app.state::<Arc<Updates>>().inner().clone();
    let good = {
        let i = updates.inner();
        i.says.on
            && i.ready.is_some()
            && i.kept
                .tried
                .as_ref()
                .is_none_or(|t| now().saturating_sub(t.at) >= DAY)
    };
    // A password window right after Quit would come unasked.
    if good && !updates.admin {
        drop(updates.setup(&[]));
    }
}

#[tauri::command]
pub async fn updates(what: Do, window: tauri::WebviewWindow) -> Result<Says, String> {
    let app = window.app_handle().clone();
    if let Do::Typed {
        probe,
        any,
        now,
        saving,
    } = what
    {
        let u = app.state::<Arc<Updates>>();
        let mut i = u.inner().inner();
        i.typed.reply(probe, window.label(), any, now, saving);
        return Ok(i.says.clone());
    }
    // It can wait for the engine, and look at a file of many megabytes.
    tauri::async_runtime::spawn_blocking(move || answer(what, app))
        .await
        .map_err(|e| e.to_string())
}

fn answer(what: Do, app: AppHandle) -> Says {
    let u = app.state::<Arc<Updates>>().inner().clone();
    let (busy, round) = {
        let i = u.inner();
        (i.says.doing, i.round)
    };
    match what {
        Do::Look if u.source.is_some() && busy.is_none() => {
            u.asked.store(true, Ordering::SeqCst);
            u.wake.notify_all();
            u.say(&app, |i| i.says.doing = Some("looking"))
        }
        Do::On { on } => u.say(&app, |i| u.set_on(i, on)),
        Do::Install { anyway } if u.inner().ready.is_some() && busy.is_none() => {
            u.install(&app, Restart::Click(anyway, round));
            u.inner().says.clone()
        }
        Do::Cancel => u.say(&app, Inner::cancel),
        Do::Seen => u.say(&app, |i| {
            (i.kept.done, i.says.done) = (None, None);
            u.save(i);
        }),
        _ => u.inner().says.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_checks_both_download_and_install_drives_when_known() {
        let download = Path::new("C:/data/update");
        let program = Path::new("D:/apps/Savrion");
        let short = |data, app| {
            short_on_space(download, Some(program), 10, |path| {
                if path == download {
                    data
                } else {
                    assert_eq!(path, program);
                    app
                }
            })
        };
        assert!(short(Some(60), Some(0)));
        assert!(short(Some(59), Some(60)));
        assert!(short(None, Some(59)));
        assert!(!short(Some(60), Some(60)));
        assert!(!short(Some(60), None));
        assert!(!short(None, None));
    }

    /// What a restart meets. Each answer is taken in turn, and the last one stays.
    struct Pretend<'a> {
        gate: &'a Pending,
        calm: Option<Calm>,
        typed: std::cell::RefCell<Vec<Option<Drafts>>>,
        away: std::cell::RefCell<Vec<bool>>,
        starts: bool,
        refuses: bool,
        stop: Option<Outcome>,
        did: std::cell::RefCell<Vec<&'static str>>,
    }

    struct PretendSetup(bool, std::rc::Rc<std::cell::Cell<bool>>);
    impl Helper for PretendSetup {
        fn ended(&mut self) -> bool {
            self.0
        }
        fn call_off(&mut self) {
            self.1.set(true);
        }
    }

    impl<'a> Pretend<'a> {
        fn new(gate: &'a Pending) -> Self {
            Self {
                gate,
                calm: Some(Calm::default()),
                typed: vec![Some(Drafts::default())].into(),
                away: vec![true].into(),
                starts: true,
                refuses: false,
                stop: Some(Outcome::Ok(Reply::Done)),
                did: Default::default(),
            }
        }
        fn next<T: Copy>(of: &std::cell::RefCell<Vec<T>>) -> T {
            let mut all = of.borrow_mut();
            if all.len() > 1 { all.remove(0) } else { all[0] }
        }
    }

    thread_local!(static CALLED_OFF: std::rc::Rc<std::cell::Cell<bool>> = Default::default());

    impl Around for Pretend<'_> {
        type Setup = PretendSetup;
        fn calm(&self) -> Option<Calm> {
            self.calm.clone()
        }
        fn stop(&self, _: Call) -> Option<Outcome> {
            assert!(self.gate.taken(), "the window could start its engine again");
            self.did.borrow_mut().push("stop");
            self.stop.clone()
        }
        fn typed(&self) -> Option<Drafts> {
            assert!(self.gate.taken());
            Self::next(&self.typed)
        }
        fn away(&self) -> bool {
            Self::next(&self.away)
        }
        fn show(&self, _: &Says) {}
        fn setup(&self, _: &[&str]) -> Result<PretendSetup, (Kind, String)> {
            self.did.borrow_mut().push("setup");
            match self.starts {
                true => Ok(PretendSetup(self.refuses, CALLED_OFF.with(Clone::clone))),
                false => Err((Kind::Start, "It can’t be started".into())),
            }
        }
        fn end(&self) {
            assert!(self.gate.taken(), "nothing starts the engine again now");
            self.did.borrow_mut().push("end");
        }
    }

    /// What was done, whether setup was called off, and whether quitting and connecting are possible again.
    fn restarts(
        request: Restart,
        change: impl FnOnce(&mut Pretend, &mut Inner),
    ) -> (Vec<&'static str>, bool, bool) {
        let data = tempfile::tempdir().unwrap();
        let (u, gate) = (Updates::new(data.path()), Pending::default());
        let mut around = Pretend::new(&gate);
        {
            let mut i = u.inner();
            i.says.on = true;
            if matches!(request, Restart::Delayed(_)) {
                i.says.doing = Some("waiting");
            }
            change(&mut around, &mut i);
        }
        CALLED_OFF.with(|c| c.set(false));
        u.restart(&around, &gate, request);
        let did = around.did.take();
        (did, CALLED_OFF.with(|c| c.get()), !gate.taken())
    }

    #[test]
    fn a_restart_keeps_the_engine_from_coming_back_until_savrion_is_gone() {
        for request in [
            Restart::Click(false, 0),
            Restart::Click(true, 0),
            Restart::Delayed(0),
            Restart::Quiet,
        ] {
            let all = vec!["setup", "stop", "end"];
            assert_eq!(restarts(request, |_, _| {}), (all, false, false));
        }
    }

    #[test]
    fn a_restart_that_is_not_needed_or_not_possible_now_lets_go() {
        let click = Restart::Click(false, 0);
        let nothing = (vec![], false, true);
        // The window came back.
        assert_eq!(
            restarts(Restart::Quiet, |a, _| a.away = vec![false].into()),
            nothing
        );
        assert_eq!(restarts(click, |a, _| a.calm = None), nothing);
        assert_eq!(restarts(click, |a, _| a.typed = vec![None].into()), nothing);
        let works = Calm {
            works: vec!["Fix the total".into()],
            ..Calm::default()
        };
        assert_eq!(restarts(click, |a, _| a.calm = Some(works)), nothing);
        // The user cancelled in the meantime, which counts a round further.
        assert_eq!(restarts(click, |_, i| i.round = 1), nothing);
        assert_eq!(restarts(Restart::Delayed(0), |_, i| i.cancel()), nothing);
    }

    #[test]
    fn a_setup_that_does_not_start_lets_go() {
        let end = restarts(Restart::Click(false, 0), |a, _| a.starts = false);
        assert_eq!(end, (vec!["setup"], false, true));
    }

    #[test]
    fn an_engine_that_says_no_lets_go_and_calls_setup_off() {
        let website = Calm {
            runs: vec!["npm run dev".into()],
            ..Calm::default()
        };
        for stop in [None, Some(Outcome::Ok(Reply::Calm { calm: website }))] {
            for request in [
                Restart::Click(false, 0),
                Restart::Delayed(0),
                Restart::Quiet,
            ] {
                let stop = stop.clone();
                let end = restarts(request, |a, _| a.stop = stop);
                assert_eq!(end, (vec!["setup", "stop"], true, true));
            }
        }
    }

    #[test]
    fn a_setup_that_refuses_lets_go() {
        let end = restarts(Restart::Click(false, 0), |a, _| a.refuses = true);
        assert_eq!(end, (vec!["setup", "stop"], false, true));
    }

    #[test]
    fn a_draft_at_the_last_moment_lets_go_and_calls_setup_off() {
        let calm = Some(Drafts::default());
        let saving = Some(Drafts {
            saving: true,
            ..Drafts::default()
        });
        let off = (vec!["setup", "stop"], true, true);
        for last in [None, saving] {
            for request in [
                Restart::Click(false, 0),
                Restart::Delayed(0),
                Restart::Quiet,
            ] {
                let end = restarts(request, |a, _| a.typed = vec![calm, last].into());
                assert_eq!(end, off);
            }
        }
        // The window came back at the last moment.
        let back = restarts(Restart::Quiet, |a, _| a.away = vec![true, false].into());
        assert_eq!(back, off);
    }

    #[test]
    fn a_restart_during_quitting_leaves_that_alone() {
        let data = tempfile::tempdir().unwrap();
        let (u, gate) = (Updates::new(data.path()), Pending::default());
        assert!(gate.begin());
        let around = Pretend::new(&gate);
        u.restart(&around, &gate, Restart::Click(false, 0));
        assert!(gate.taken(), "the question about quitting is still open");
        assert!(around.did.take().is_empty());
        assert_eq!(u.inner().says.problem.kind(), Some(Kind::Quitting));
    }

    #[test]
    fn restart_while_quitting_says_so_and_a_waiting_restart_stays_queued() {
        let mut i = Inner::default();
        i.quitting(Restart::Click(false, 0));
        assert!(i.says.problem.text().unwrap().contains("busy quitting"));
        let mut i = Inner::default();
        i.says.doing = Some("waiting");
        i.quitting(Restart::Delayed(0));
        assert_eq!(i.says.doing, Some("waiting"));
        assert_eq!(i.says.problem.text(), None);
        i.quitting(Restart::Quiet);
        assert_eq!(i.says.problem.text(), None);
    }

    #[test]
    fn a_missing_version_list_is_not_up_to_date_on_a_manual_check() {
        let mut i = Inner::default();
        assert!(i.checked(Ok(Listed::No), true, false));
        assert!(
            i.says
                .problem
                .text()
                .unwrap()
                .contains("couldn’t check for updates")
        );
        // The daily check stays silent and waits for the next day.
        let mut i = Inner::default();
        assert!(i.checked(Ok(Listed::No), false, false));
        assert_eq!(i.says.problem.text(), None);
        assert!(i.kept.looked.is_some());
        // Nothing was looked at, so the page doesn't say that no newer version was found.
        assert_eq!((i.kept.seen, i.says.looked), (None, None));
        let mut i = Inner::default();
        assert!(i.checked(Ok(Listed::No), true, true));
        assert_eq!(i.says.problem.text(), None);
        let mut i = Inner::default();
        assert!(i.checked(Ok(Listed::Yes), true, false));
        assert_eq!(i.says.problem.text(), None);
        assert!(i.says.looked.is_some() && i.kept.seen == i.says.looked);
        // A later look without the list keeps the time of the last real one.
        let seen = i.says.looked;
        assert!(i.checked(Ok(Listed::No), false, false));
        assert_eq!((i.kept.seen, i.says.looked), (seen, seen));
    }

    #[test]
    fn pending_saves_or_missing_replies_block_even_an_explicit_restart() {
        let saving = Drafts {
            saving: true,
            ..Drafts::default()
        };
        for request in [
            Restart::Quiet,
            Restart::Delayed(0),
            Restart::Click(false, 0),
            Restart::Click(true, 0),
        ] {
            for reply in [None, Some(saving)] {
                let mut i = Inner::default();
                i.says.on = true;
                let delayed = matches!(request, Restart::Delayed(_));
                i.says.doing = delayed.then_some("waiting");
                assert!(!i.prepare(request, Some(Calm::default()), reply));
                assert_eq!(i.says.doing, delayed.then_some("waiting"));
                assert_eq!(
                    i.says.problem.text().is_some(),
                    matches!(request, Restart::Click(..))
                );
                assert!(i.prepare(request, Some(Calm::default()), Some(Drafts::default())));
                assert_eq!(i.says.problem.text(), None);
            }
        }
    }

    #[test]
    fn delayed_restart_stops_naming_finished_work_while_typing() {
        let mut i = Inner::default();
        let working = Calm {
            works: vec!["a task".into()],
            ..Calm::default()
        };
        let typing = Some(Drafts {
            now: true,
            ..Drafts::default()
        });
        assert!(!i.prepare(Restart::Click(false, 0), Some(working.clone()), typing));
        assert_eq!(i.says.calm.as_ref(), Some(&working));
        assert!(!i.prepare(Restart::Delayed(0), Some(Calm::default()), typing));
        assert_eq!(i.says.doing, Some("waiting"));
        assert!(i.says.calm.as_ref().is_none_or(|c| c.works.is_empty()));
        i.cancel();
        assert!(!i.prepare(Restart::Delayed(0), Some(working), typing));
        assert!(i.says.doing.is_none() && i.says.calm.is_none());
    }

    #[test]
    fn completed_drafts_keep_the_existing_typing_policy() {
        for any in [false, true] {
            for now in [false, true] {
                let drafts = Some(Drafts {
                    any,
                    now,
                    saving: false,
                });
                let mut i = Inner::default();
                i.says.on = true;
                assert_eq!(
                    i.prepare(Restart::Quiet, Some(Calm::default()), drafts),
                    !any && !now
                );
                i.says.doing = Some("waiting");
                assert_eq!(
                    i.prepare(Restart::Delayed(0), Some(Calm::default()), drafts),
                    !now
                );
                i.says.doing = None;
                assert!(i.prepare(Restart::Click(false, 0), Some(Calm::default()), drafts));
            }
        }
    }

    #[test]
    fn quit_rechecks_updates_after_waiting_for_the_engine() {
        let current = Some(Drafts {
            now: true,
            ..Drafts::default()
        });
        let saved = Some(Drafts {
            any: true,
            ..Drafts::default()
        });
        for request in [
            Restart::Click(false, 0),
            Restart::Click(true, 0),
            Restart::Delayed(0),
            Restart::Quiet,
        ] {
            assert!(!request.can_exit(None));
            assert!(!request.can_exit(Some(Drafts {
                saving: true,
                ..Drafts::default()
            })));
            assert!(request.can_exit(Some(Drafts::default())));
            assert_eq!(
                request.can_exit(current),
                matches!(request, Restart::Click(..))
            );
            assert_eq!(request.can_exit(saved), !matches!(request, Restart::Quiet));
        }
    }

    #[test]
    fn windows_quit_distinguishes_a_missing_page_from_an_unsaved_draft() {
        let mut t = Typing::default();
        let labels = || BTreeSet::from(["main".to_owned(), "chat-1".to_owned()]);
        let first = t.ask(labels());
        t.reply(first, "main", true, true, false);
        assert_eq!(quit_drafts(false, t.result(first)), QuitDrafts::Unknown);
        t.reply(first, "chat-1", false, false, true);
        assert_eq!(quit_drafts(false, t.result(first)), QuitDrafts::Saving);
        let again = t.ask(labels());
        t.reply(first, "chat-1", false, false, false);
        t.reply(again, "main", true, true, false);
        assert_eq!(quit_drafts(false, t.result(again)), QuitDrafts::Unknown);
        t.reply(again, "chat-1", false, false, false);
        assert_eq!(quit_drafts(false, t.result(again)), QuitDrafts::Saved);
        assert_eq!(quit_drafts(true, None), QuitDrafts::NoWindows);
        assert_eq!(quit_drafts(false, None), QuitDrafts::Unknown);
    }

    #[test]
    fn mac_quit_requires_a_fresh_save_from_every_window() {
        let mut t = Typing::default();
        let windows = || BTreeSet::from(["main".to_owned(), "chat-1".to_owned()]);
        let probe = t.ask(windows());
        t.reply(probe, "main", true, true, false);
        assert!(!saved_for_explicit_quit(t.result(probe)));
        t.reply(probe, "chat-1", false, false, true);
        assert!(!saved_for_explicit_quit(t.result(probe)));
        let next = t.ask(windows());
        t.reply(next, "main", true, true, false);
        t.reply(probe, "chat-1", false, false, false);
        assert!(!saved_for_explicit_quit(t.result(next)));
        t.reply(next, "chat-1", true, true, false);
        assert!(saved_for_explicit_quit(t.result(next)));
    }

    #[test]
    fn detached_draft_save_counts_until_the_next_complete_probe() {
        let mut t = Typing::default();
        let windows = || BTreeSet::from(["main".to_owned(), "chat-1".to_owned()]);
        let probe = t.ask(windows());
        t.reply(probe, "chat-1", false, false, true);
        assert_eq!(t.result(probe), None);
        t.reply(probe, "main", false, false, false);
        assert!(t.result(probe).unwrap().saving);
        let next = t.ask(windows());
        t.reply(probe, "chat-1", false, false, true);
        t.reply(next, "chat-1", false, false, false);
        t.reply(next, "main", false, false, false);
        assert_eq!(t.result(next), Some(Drafts::default()));
        assert_eq!(t.result(probe), None);
    }

    #[test]
    fn typed_replies_accept_absent_saving_but_require_boolean_when_present() {
        let reply = r#"{"do":"typed","probe":42,"any":true,"now":false}"#;
        assert!(matches!(
            serde_json::from_str::<Do>(reply),
            Ok(Do::Typed { saving: false, .. })
        ));
        let with = |value| reply.replace('}', &format!(r#","saving":{value}}}"#));
        assert!(matches!(
            serde_json::from_str::<Do>(&with("true")),
            Ok(Do::Typed { saving: true, .. })
        ));
        assert!(serde_json::from_str::<Do>(&with("null")).is_err());
    }

    #[test]
    fn update_preference_save_failure_can_be_retried_without_reenabling_checks() {
        let data = tempfile::tempdir().unwrap();
        let u = Updates::new(data.path());
        fs::write(&u.folder, "blocked").unwrap();
        {
            let mut i = u.inner();
            u.set_on(&mut i, false);
            assert!(!i.says.on);
            assert!(i.says.unsaved);
            assert!(u.stop.load(Ordering::SeqCst));
        }
        fs::remove_file(&u.folder).unwrap();
        {
            let mut i = u.inner();
            u.set_on(&mut i, false);
            assert!(!i.says.unsaved);
            assert!(!i.says.on);
        }
        assert!(!Updates::new(data.path()).inner().says.on);
    }

    #[test]
    fn cancelling_while_checking_cannot_restart_or_resume_waiting() {
        let mut i = Inner::default();
        let busy = Calm {
            works: vec!["a task".into()],
            ..Calm::default()
        };
        let click = Restart::Click(false, i.round);
        assert!(!i.prepare(click, Some(busy.clone()), Some(Drafts::default())));
        assert_eq!(i.says.doing, Some("waiting"));
        let old = Restart::Delayed(i.round);
        i.cancel();
        assert!(!i.prepare(click, Some(Calm::default()), Some(Drafts::default())));
        assert!(!i.prepare(old, Some(Calm::default()), Some(Drafts::default())));
        assert!(!i.prepare(old, Some(busy.clone()), Some(Drafts::default())));
        assert_eq!(i.says.doing, None);
        assert!(!i.prepare(
            Restart::Click(false, i.round),
            Some(busy),
            Some(Drafts::default())
        ));
        assert!(!i.prepare(old, Some(Calm::default()), Some(Drafts::default())));
        assert!(i.prepare(
            Restart::Delayed(i.round),
            Some(Calm::default()),
            Some(Drafts::default())
        ));
        assert_eq!(i.says.doing, Some("installing"));
    }

    #[test]
    fn quiet_restart_never_becomes_a_user_requested_retry() {
        let mut i = Inner::default();
        i.says.on = true;
        assert!(i.prepare(
            Restart::Quiet,
            Some(Calm::default()),
            Some(Drafts::default())
        ));
        i.refused(Restart::Quiet, stopped(None).unwrap_err());
        assert_eq!(i.says.doing, None);
        i.says.on = false;
        assert!(!i.prepare(
            Restart::Delayed(i.round),
            Some(Calm::default()),
            Some(Drafts {
                any: true,
                ..Drafts::default()
            })
        ));
    }

    #[test]
    fn a_website_at_the_final_stop_returns_to_the_warning() {
        let mut i = Inner::default();
        let site = Calm {
            runs: vec!["website".into()],
            ..Calm::default()
        };
        for request in [
            Restart::Quiet,
            Restart::Delayed(0),
            Restart::Click(false, 0),
        ] {
            assert!(matches!(request.stop_call(), Call::EngineStopForUpdate {}));
        }
        assert!(matches!(
            Restart::Click(true, 0).stop_call(),
            Call::EngineStop {}
        ));
        assert!(i.prepare(
            Restart::Click(false, i.round),
            Some(Calm::default()),
            Some(Drafts::default())
        ));
        let reply = Some(Outcome::Ok(Reply::Calm { calm: site.clone() }));
        i.refused(Restart::Click(false, i.round), stopped(reply).unwrap_err());
        assert_eq!(i.says.doing, None);
        assert_eq!(i.says.calm, Some(site));
        assert!(stopped(Some(Outcome::Ok(Reply::Done))).is_ok());
    }

    #[test]
    fn postponed_restart_still_warns_about_a_website() {
        let mut i = Inner::default();
        i.says.doing = Some("waiting");
        let site = Calm {
            runs: vec!["website".into()],
            ..Calm::default()
        };
        assert!(!i.prepare(
            Restart::Delayed(i.round),
            Some(site.clone()),
            Some(Drafts::default())
        ));
        assert_eq!(i.says.calm, Some(site.clone()));
        assert_eq!(i.says.doing, None);
        assert!(i.prepare(
            Restart::Click(true, i.round),
            Some(site),
            Some(Drafts::default())
        ));
    }

    #[test]
    fn wait_for_every_window_and_ignore_old_or_duplicate_replies() {
        let windows = || {
            ["main".to_owned(), "chat-1".to_owned()]
                .into_iter()
                .collect()
        };
        let mut t = Typing::default();
        let old = t.ask(windows());
        let current = t.ask(windows());
        t.reply(current, "main", false, false, false);
        t.reply(current, "main", false, false, false);
        t.reply(old, "chat-1", false, false, false);
        assert_eq!(t.result(current), None);
        t.reply(current, "chat-1", true, true, false);
        assert_eq!(
            t.result(current),
            Some(Drafts {
                any: true,
                now: true,
                saving: false
            })
        );
        let next = t.ask(windows());
        t.reply(next, "chat-1", true, false, false);
        assert_eq!(t.result(next), None);
        t.reply(next, "main", false, false, false);
        assert_eq!(
            t.result(next),
            Some(Drafts {
                any: true,
                now: false,
                saving: false
            })
        );
    }

    fn kind_of(i: &Inner) -> Option<Kind> {
        assert_eq!(
            i.says.problem.text().is_some(),
            i.says.problem.kind().is_some()
        );
        i.says.problem.kind()
    }

    #[test]
    fn every_failed_check_names_its_kind() {
        let kept = || Miss::Kept(io::Error::other("denied"));
        let cases = [
            (Ok(Listed::No), Kind::Unlisted),
            (Err(Miss::Away), Kind::Offline),
            (Err(Miss::Missing), Kind::Pending),
            (Err(Miss::Broken), Kind::Broken),
            (Err(Miss::Wrong), Kind::Unsigned),
            (
                Err(Miss::Kept(io::ErrorKind::StorageFull.into())),
                Kind::Room,
            ),
            (Err(kept()), Kind::Save),
            (Ok(Listed::Manual("0.2.0".into())), Kind::Manual),
        ];
        for (end, kind) in cases {
            let mut i = Inner::default();
            i.checked(end, true, false);
            assert_eq!(kind_of(&i), Some(kind));
        }
        // A new check, or one that went well, clears both.
        let mut i = Inner::default();
        i.checked(Err(Miss::Broken), true, false);
        i.checked(Ok(Listed::Yes), true, false);
        assert_eq!(kind_of(&i), None);
        // Without internet nobody waits for it, unless the user asked.
        let mut i = Inner::default();
        i.checked(Err(Miss::Away), false, false);
        assert_eq!(kind_of(&i), None);
        // A copy from a package hears of a new version also from the daily check.
        let mut i = Inner::default();
        i.checked(Ok(Listed::Manual("0.2.0".into())), false, false);
        assert_eq!(kind_of(&i), Some(Kind::Manual));
        assert!(
            i.says
                .problem
                .text()
                .unwrap()
                .starts_with("Savrion 0.2.0 is out")
        );
        assert!(i.says.looked.is_some());
    }

    #[test]
    fn every_refused_restart_names_its_kind() {
        let mut i = Inner::default();
        i.quitting(Restart::Click(false, 0));
        assert_eq!(kind_of(&i), Some(Kind::Quitting));
        let saving = Some(Drafts {
            saving: true,
            ..Drafts::default()
        });
        for drafts in [None, saving] {
            let mut i = Inner::default();
            assert!(!i.prepare(Restart::Click(false, 0), Some(Calm::default()), drafts));
            assert_eq!(kind_of(&i), Some(Kind::Drafts));
            assert!(i.prepare(
                Restart::Click(false, 0),
                Some(Calm::default()),
                Some(Drafts::default())
            ));
            assert_eq!(kind_of(&i), None);
        }
        let mut i = Inner::default();
        assert!(!i.prepare(Restart::Click(false, 0), None, Some(Drafts::default())));
        assert_eq!(kind_of(&i), Some(Kind::Engine));
        let mut i = Inner::default();
        i.says.version = "0.1.0".into();
        i.not_installed("0.2.0", None);
        assert_eq!(kind_of(&i), Some(Kind::Install));
        assert!(
            i.says
                .problem
                .text()
                .unwrap()
                .starts_with("Savrion 0.2.0 couldn’t be installed")
        );
    }

    #[test]
    fn the_reason_of_setup_is_told_once() {
        let data = tempfile::tempdir().unwrap();
        let u = Updates::new(data.path());
        assert_eq!(u.why_refused(), None);
        fs::create_dir_all(&u.folder).unwrap();
        let file = u.folder.join(REFUSED);
        let told = |word: &str| {
            fs::write(&file, word).unwrap();
            let why = u.why_refused();
            assert!(!file.exists());
            assert_eq!(u.why_refused(), None);
            why
        };
        // A word of a later setup, or anything else, is never shown.
        assert_eq!(told("<b>hello</b>"), None);
        let setup = include_str!("../../../packaging/setup.nsi");
        let words = |before: &str| -> BTreeSet<&str> {
            let after = setup.split(before).skip(1);
            after.filter_map(|s| s.split('"').next()).collect()
        };
        let mut all = words("!insertmacro Tell \"");
        all.extend(
            words("StrCpy $Refused \"")
                .iter()
                .filter(|w| !w.contains('$')),
        );
        assert_eq!(all.len(), 6, "{all:?}");
        for word in all {
            let why = told(word).unwrap_or_else(|| panic!("setup says {word}"));
            let mut i = Inner::default();
            i.says.version = "0.1.1".into();
            i.not_installed("0.2.0", Some(why));
            assert_eq!(kind_of(&i), Some(Kind::Install));
            assert_eq!(
                i.says.problem.text().unwrap(),
                format!(
                    "Savrion 0.2.0 couldn’t be installed, because {why}. You still have 0.1.1, and nothing changed."
                )
            );
        }
    }

    #[test]
    fn a_setup_that_ends_before_savrion_gave_up() {
        let now = Instant::now();
        let mut looks = 0;
        let third = || {
            looks += 1;
            looks == 3
        };
        assert!(gave_up(third, now + Duration::from_secs(20)));
        assert!(!gave_up(|| false, now + Duration::from_millis(120)));
        assert!(now.elapsed() >= Duration::from_millis(120));
        // Without time to wait it still looks once.
        assert!(gave_up(|| true, now));
    }

    #[test]
    fn every_setup_failure_names_its_kind() {
        let data = tempfile::tempdir().unwrap();
        let u = Updates::new(data.path());
        let never = |_: &Path, _: &Path, _: &[&str]| -> io::Result<std::process::Child> {
            Err(io::ErrorKind::Unsupported.into())
        };
        let kind = |folder: Option<PathBuf>| u.setup_with(folder, &[], never).err().map(|e| e.0);
        let here = Some(data.path().to_owned());
        assert_eq!(kind(here.clone()), Some(Kind::Gone));
        let file = data.path().join("setup.exe");
        fs::write(&file, b"not a program").unwrap();
        fs::create_dir_all(&u.folder).unwrap();
        fs::write(u.folder.join(REFUSED), "busy").unwrap();
        let sum = here::sum_of(&mut File::open(&file).unwrap()).unwrap();
        let list = serde_json::json!({ "what": release::WHAT, "version": "9.0.0", "file": "setup.exe", "size": 13, "sha256": sum });
        let r: Release = serde_json::from_value(list).unwrap();
        u.inner().ready = Some((r, file.clone()));
        assert_eq!(kind(None), Some(Kind::Uninstalled));
        // The installer couldn't start: the download stays, and so does nothing of the attempt.
        assert_eq!(kind(here.clone()), Some(Kind::Start));
        {
            let i = u.inner();
            assert!(i.ready.is_some() && i.kept.tried.is_none());
        }
        assert_eq!(u.why_refused(), None, "of an earlier try");
        fs::write(&file, b"changed by someone").unwrap();
        assert_eq!(kind(here), Some(Kind::Changed));
        assert!(u.inner().ready.is_none());
    }

    #[test]
    fn kind_travels_next_to_problem_and_old_pages_keep_reading_problem() {
        let mut i = Inner::default();
        let json = |i: &Inner| serde_json::to_value(&i.says).unwrap();
        assert_eq!(json(&i)["problem"], serde_json::Value::Null);
        assert_eq!(json(&i)["kind"], serde_json::Value::Null);
        i.checked(Err(Miss::Away), true, false);
        assert_eq!(json(&i)["kind"], "offline");
        assert!(
            json(&i)["problem"]
                .as_str()
                .unwrap()
                .contains("no connection")
        );
        let names = [
            (Kind::Offline, "offline"),
            (Kind::Pending, "pending"),
            (Kind::Unlisted, "unlisted"),
            (Kind::Broken, "broken"),
            (Kind::Unsigned, "unsigned"),
            (Kind::Room, "room"),
            (Kind::Save, "save"),
            (Kind::Install, "install"),
            (Kind::Drafts, "drafts"),
            (Kind::Engine, "engine"),
            (Kind::Quitting, "quitting"),
            (Kind::Gone, "gone"),
            (Kind::Changed, "changed"),
            (Kind::Start, "start"),
            (Kind::Uninstalled, "uninstalled"),
            (Kind::Manual, "manual"),
        ];
        // ui/src/updates.ts knows these names.
        for (kind, name) in names {
            assert_eq!(serde_json::to_value(kind).unwrap(), name);
        }
    }

    #[test]
    fn the_page_hears_from_the_start_how_this_copy_installs() {
        // One that replaces itself, a .deb and an .rpm. ui/src/updates.ts reads both names.
        for (manual, admin) in [(false, false), (false, true), (true, false)] {
            let data = tempfile::tempdir().unwrap();
            let u = Updates::of(data.path(), manual, admin);
            let says = serde_json::to_value(&u.inner().says).unwrap();
            assert_eq!(says["manual"], manual);
            assert_eq!(says["admin"], admin);
            assert_eq!(
                says["problem"],
                serde_json::Value::Null,
                "nothing is out yet"
            );
        }
    }

    #[test]
    fn a_copy_that_was_not_installed_says_so_without_a_problem() {
        let data = tempfile::tempdir().unwrap();
        // The test program has no uninstall.exe next to it.
        let says = serde_json::to_value(&Updates::new(data.path()).inner().says).unwrap();
        assert_eq!(says["can"], false);
        assert_eq!(says["problem"], serde_json::Value::Null);
        let expected = if source::source(false, false).is_some() && !manual() {
            serde_json::json!("uninstalled")
        } else {
            serde_json::Value::Null
        };
        assert_eq!(says["kind"], expected);
    }
}
