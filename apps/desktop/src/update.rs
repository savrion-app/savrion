//! New versions of Savrion itself. It asks for the newest version at a calm moment, at most once a day, and when the user clicks.
//! It fetches the setup program in the background, and nothing of it runs before the signature and the sum are right.
//!
//! It's installed when the user says so, after Quit, or by itself once the window has been away in the tray for a while. Never
//! while something works. Setup does the rest, see packaging/setup.nsi: it changes all files in one go or none.
//!
//! The way: `look` (is there one?) -> `fetch` (into `update/`) -> `ready` -> `install` (setup starts, Savrion ends) -> the next
//! start finds its own version and says what is new, or the old one and says that it didn't work.

#[cfg(windows)]
mod here;
#[cfg(not(windows))]
#[path = "update/elsewhere.rs"]
mod here;
mod mend;
mod release;
mod source;

pub use mend::mend;

#[cfg(windows)]
use crate::hidden;
use crate::link::Link;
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
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const DAY: u64 = 86_400_000;
/// Without an answer it tries again sooner: nothing was asked yet.
const HOUR: u64 = 3_600_000;
/// How often it looks whether the window is away, before it goes on by itself. See `Source::every`.
const AWAY: u32 = 10;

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
    problem: Option<String>,
    /// What works now, or what would end. Only after the user wanted to install.
    calm: Option<Calm>,
    /// This version came just now.
    done: Option<New>,
}

/// In `update/state.json`.
#[derive(Serialize, Deserialize, Default)]
struct Kept {
    #[serde(default)]
    off: bool,
    looked: Option<u64>,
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

#[derive(Clone, Copy)]
enum Restart {
    Click(bool, u64),
    Delayed(u64),
    Quiet,
}

impl Inner {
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
                    self.says.problem = Some(if drafts.is_some() {
                        "A draft hasn’t been saved yet. Try again in a moment.".into()
                    } else {
                        "Couldn’t check your drafts. Try again.".into()
                    });
                }
                return false;
            }
            Some(d) => match request {
                Restart::Quiet if d.any || d.now => return false,
                Restart::Delayed(_) if d.now => return false,
                Restart::Click(..) => self.says.problem = None,
                _ => {}
            },
        }
        let Some(calm) = calm else {
            self.says.doing = None;
            self.says.problem = Some(
                "Savrion’s engine doesn’t answer, so nothing was installed. Try it again.".into(),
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

pub struct Updates {
    source: Option<Source>,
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

/// The folder of this Savrion, when setup made it. Any other copy is left alone.
fn installed() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_owned();
    folder.join("uninstall.exe").is_file().then_some(folder)
}

/// Setup works at this moment, after `install` or `quit`. A start of Savrion then waits for it.
pub fn at_work(data: &Path) -> bool {
    let kept: Option<Kept> = computer::load(&data.join("update/state.json"));
    kept.and_then(|k| k.tried)
        .is_some_and(|t| now().saturating_sub(t.at) < 180_000)
}

impl Updates {
    pub fn new(data: &Path) -> Arc<Updates> {
        let source = source::source().filter(|_| installed().is_some());
        let folder = data.join("update");
        let kept: Kept = computer::load(&folder.join("state.json")).unwrap_or_default();
        let (a, b, c) = mine();
        let says = Says {
            can: source.is_some(),
            on: !kept.off,
            version: format!("{a}.{b}.{c}"),
            looked: kept.looked,
            ..Says::default()
        };
        Arc::new(Updates {
            source,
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
        self.say(app, |i| {
            let me = mine();
            if let Some(t) = i.kept.tried.clone() {
                if release::version(&t.new.version) <= Some(me) {
                    (i.kept.done, i.kept.tried) = (Some(t.new), None);
                    self.save(i);
                } else {
                    i.says.problem = Some(format!(
                        "Savrion {} couldn’t be installed. You still have {}, and nothing changed.",
                        t.new.version, i.says.version
                    ));
                }
            }
            i.says.done = i.kept.done.clone();
            match found {
                Some((r, file)) if release::version(&r.version) > Some(me) => put(i, r, file),
                _ => {
                    self.tidy();
                    if i.kept.tried.take().is_some() {
                        self.save(i);
                    }
                }
            }
        });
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
        let r = release::read(&list, &source.keys, here::signed)?;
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

            let seen = app
                .get_webview_window("main")
                .is_none_or(|w| w.is_visible().unwrap_or(true));
            away = if seen || app.state::<crate::chats::Chats>().any() {
                0
            } else {
                away + 1
            };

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
            } else if ready && fresh && away >= AWAY {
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
            (i.says.doing, i.says.problem, i.says.calm) = (Some("looking"), None, None)
        });
        let end = self.newest(app, source);
        self.say(app, |i| {
            i.says.doing = None;
            match &end {
                Err(Miss::Away) => i.not_before = now() + HOUR,
                _ => {
                    i.kept.looked = Some(now());
                    i.says.looked = i.kept.looked;
                    self.save(i);
                }
            }
            i.says.problem = match end {
                Ok(()) => None,
                Err(_) if self.stop.load(Ordering::SeqCst) => None,
                // Being without internet is nothing to worry about, unless somebody waits for it.
                Err(Miss::Away) if !by_user => None,
                Err(Miss::Away) => Some("There is no connection to the list of versions now. Savrion tries it again later.".into()),
                Err(Miss::Broken) => Some("The new version didn’t come in whole, so it was thrown away. Savrion tries it again tomorrow.".into()),
                Err(Miss::Wrong) => Some("What came in wasn’t signed by the makers of Savrion, so it was thrown away. Nothing of it ran.".into()),
                Err(Miss::Kept(e)) if e.kind() == io::ErrorKind::StorageFull => Some("There is not enough room on this disk for the new version.".into()),
                Err(Miss::Kept(e)) => Some(format!("The new version couldn’t be saved: {e}")),
            };
        });
    }

    fn newest(&self, app: &AppHandle, source: &Source) -> Result<(), Miss> {
        let mut list = vec![];
        here::get(&format!("{}{}", source.at, source::LIST), |part| {
            list.extend(part);
            if list.len() > 1 << 16 {
                Err(io::ErrorKind::InvalidData.into())
            } else {
                Ok(())
            }
        })
        .map_err(|m| {
            if matches!(m, Miss::Kept(_)) {
                Miss::Wrong
            } else {
                m
            }
        })?;
        let r = release::read(&list, &source.keys, here::signed).ok_or(Miss::Wrong)?;
        let version = release::version(&r.version);
        let better = version > Some(mine())
            && self
                .inner()
                .ready
                .as_ref()
                .is_none_or(|(old, _)| version > release::version(&old.version));
        if !better {
            return Ok(());
        }
        self.say(app, |i| (i.says.doing, i.says.part) = (Some("getting"), 0));
        fs::create_dir_all(&self.folder).map_err(Miss::Kept)?;
        // Setup puts the new programs next to the old ones first. They are about three times as large as setup itself.
        if here::free(&self.folder).is_some_and(|free| free < r.size.saturating_mul(6)) {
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
        Ok(())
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

    /// `quiet`: the window was away, and stays away.
    fn install(&self, app: &AppHandle, request: Restart) {
        let calm = calm(app);
        // Ask after the engine replies, as close as possible to the restart decision.
        let drafts = self.typed(app);
        let mut start = false;
        self.say(app, |i| start = i.prepare(request, calm, drafts));
        if !start {
            return;
        }
        let quiet = matches!(request, Restart::Quiet);
        let mut setup = match self.setup(&["/R", if quiet { "/TRAY" } else { "" }]) {
            Ok(setup) => setup,
            Err(why) => {
                self.say(app, |i| (i.says.doing, i.says.problem) = (None, Some(why)));
                return;
            }
        };
        // Setup waits until this window is gone. The engine has the last word: something may have begun just now.
        let stop = ask(app, Call::EngineStop {});
        if !matches!(stop, Some(Outcome::Ok(_))) {
            let _ = setup.kill();
            let _ = setup.wait();
            self.say(app, |i| {
                i.kept.tried = None;
                self.save(i);
                i.says.doing = Some("waiting");
            });
            return;
        }
        shell::end(app);
    }

    /// Starts setup, hidden. It changes nothing before Savrion is gone.
    fn setup(&self, how: &[&str]) -> Result<std::process::Child, String> {
        let (r, file) = self
            .inner()
            .ready
            .clone()
            .ok_or("There is no new version anymore.")?;
        let folder =
            installed().ok_or("This copy of Savrion wasn’t installed, so it can’t be updated.")?;
        // Nobody can change it anymore between this look and its start.
        let Some(held) = whole(&r, &file) else {
            let mut i = self.inner();
            (i.ready, i.says.ready) = (None, None);
            i.kept.looked = None;
            self.save(&mut i);
            self.tidy();
            return Err("The new version on this disk was changed, so it was thrown away. Nothing of it ran.".into());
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
        let started = start(&file, &folder, how);
        drop(held);
        started.map_err(|e| {
            i.kept.tried = None;
            self.save(&mut i);
            format!("The new version couldn’t be started: {e}")
        })
    }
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

#[cfg(not(windows))]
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

fn calm(app: &AppHandle) -> Option<Calm> {
    match ask(app, Call::EngineCalm {}) {
        Some(Outcome::Ok(Reply::Calm { calm })) => Some(calm),
        _ => None,
    }
}

pub fn begin(app: &AppHandle) {
    let (app, updates) = (app.clone(), app.state::<Arc<Updates>>().inner().clone());
    std::thread::spawn(move || updates.run(&app));
}

/// The user quit Savrion, and nothing works anymore. A good moment, and it starts again when the user does that.
pub fn at_quit(app: &AppHandle) {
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
    if good {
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
                    i.says.problem.is_some(),
                    matches!(request, Restart::Click(..))
                );
                assert!(i.prepare(request, Some(Calm::default()), Some(Drafts::default())));
                assert_eq!(i.says.problem, None);
            }
        }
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
}
