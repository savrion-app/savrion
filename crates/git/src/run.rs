//! Starts `git`, always in a way that nothing from an agent can run along.

use crate::locks::{self, Before};
use crate::others::{self, Ours};
use crate::planted::{self, Planted};
use crate::{other, problem, sys, wait};
use protocol::{Problem, ProblemKind};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// Switches for every call. Hooks, watchers and cleaning up in the background stay off, also in the user's own folder.
const ALWAYS: [&str; 23] = [
    "core.askPass=false",
    "core.alternateRefsCommand=",
    "core.editor=false",
    "sequence.editor=false",
    "log.showSignature=false",
    "merge.gpgSign=false",
    "tag.gpgSign=false",
    "diff.autoRefreshIndex=false",
    // Empty: a fetch only gets what we ask for, from where we ask for it.
    "fetch.bundleURI=",
    // Empty and not `false`: before 2.36 that was the name of a program.
    "core.fsmonitor=",
    "core.longpaths=true",
    "core.pager=cat",
    "core.fsyncMethod=batch",
    "core.protectNTFS=true",
    "core.protectHFS=true",
    "gc.auto=0",
    "maintenance.auto=false",
    "submodule.recurse=false",
    "merge.autoStash=false",
    "merge.verifySignatures=false",
    "protocol.file.allow=always",
    "advice.detachedHead=false",
    "checkout.workers=0",
];

/// The right to work on one task or one project. Every `git` we start for it writes its errors to this same open file. So
/// if the engine is killed and that `git` goes on alone, the next engine can't get the file before it's done.
pub struct Hold {
    file: File,
}

impl Hold {
    pub fn wait(path: &Path) -> Result<Hold, Problem> {
        let mut going = None;
        loop {
            match sys::lock(path) {
                Ok(Some(file)) => return Ok(Hold { file }),
                Ok(None) => {
                    going.get_or_insert_with(wait::turn).check()?;
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(e) => {
                    return Err(other("Savrion can't use its own folder.", format!("{}: {e}", path.display())));
                }
            }
        }
    }
}

pub struct Programs {
    /// None: it wasn't there the last time we looked.
    found: Mutex<Option<Found>>,
    /// The one that didn't stay offline, with what it says of itself. It isn't asked again until something about it changes.
    refused: Mutex<Option<(PathBuf, Option<Stamp>, String)>>,
    /// A settings file with nothing in it.
    pub empty: PathBuf,
}

/// For tests: as on a computer without Git.
fn without() -> bool {
    std::env::var_os("SAVRION_NO_GIT").is_some_and(|f| Path::new(&f).exists())
}

#[derive(Clone)]
struct Found {
    /// The one on the PATH, which also finds helpers such as git-lfs.
    user: PathBuf,
    /// Git itself. On Windows the one on the PATH only starts this one.
    own: PathBuf,
    version: Version,
    /// Of both files, when we looked.
    stamps: [Option<Stamp>; 2],
}

impl Found {
    fn new(user: PathBuf, own: PathBuf, version: Version) -> Found {
        Found { stamps: [stamp(&user), stamp(&own)], user, own, version }
    }

    /// False: it went, or another version came in its place.
    fn still_there(&self) -> bool {
        let now = [stamp(&self.user), stamp(&self.own)];
        now.iter().all(Option::is_some) && now == self.stamps
    }
}

type Version = (u32, u32, u32);

/// The size of a file, and when it changed.
type Stamp = (u64, SystemTime);

fn stamp(file: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?))
}

fn found_as(user: &Path, says: &str) -> Option<String> {
    Some(format!("{}\n{}", says.trim(), user.display()))
}

fn check_version(user: &Path, says: &str) -> Result<Version, Problem> {
    // The first that merges with "ort" when nobody asks for another way, as every later Git does.
    let version = says.strip_prefix("git version ").and_then(|v| v.split_whitespace().next());
    let numbers = version.and_then(|v| {
        // A third part that isn't a number, as in a build of one's own (`2.45.GIT`), counts as the lowest.
        let mut parts = v.split('.').map(|p| p.parse::<u32>().ok());
        Some((parts.next()??, parts.next()??, parts.next().flatten().unwrap_or(0)))
    });
    if let Some(v) = numbers.filter(|v| *v >= (2, 34, 0)) {
        return Ok(v);
    }
    let text = format!(
        "Savrion needs Git 2.34 or newer. It found {}. Update that copy or put the newer Git first in PATH and restart Savrion.",
        user.display()
    );
    Err(problem(ProblemKind::GitMissing, &text, found_as(user, says)))
}

fn not_updated(user: &Path, says: &str) -> Problem {
    let text = format!(
        "Git in {} misses a security update from May 2024. Install the updates of your system, or Git 2.45.1 or newer.",
        user.display()
    );
    problem(ProblemKind::GitMissing, &text, found_as(user, says))
}

/// `GIT_NO_LAZY_FETCH` came in 2.45.0, but there some commands still go around it. The security updates of May 2024
/// (CVE-2024-32465) put it in the one place where every such fetch begins: 2.45.1, 2.44.1, 2.43.4 and
/// so on down to 2.39.4, and the Git of Ubuntu 24.04 and 22.04, which kept the numbers 2.43.0 and 2.34.1. So Git itself is asked, with a partial clone of ours that misses an object, and
/// through a command that goes around the first form. The sentence we look for is only said in that one place. A Git that
/// doesn't listen goes looking for the remote, and it isn't allowed to reach that either.
///
/// None: it said something else, such as when it was ended halfway. That counts as no, and is asked again.
fn stays_offline(git: Run, user: &Path, home: &Path) -> Result<Option<bool>, Problem> {
    static ASKED: AtomicU64 = AtomicU64::new(0);
    // In the trash, so that what stays behind goes at the next start.
    let dir =
        home.join("trash").join(format!("offline-{}-{}", std::process::id(), ASKED.fetch_add(1, Ordering::Relaxed)));
    let object = "1".repeat(40) + "\n";
    let clone = "[core]\n\trepositoryformatversion = 1\n\tbare = true\n[extensions]\n\tpartialClone = away\n\
        [remote \"away\"]\n\turl = file:///nowhere\n\tpromisor = true\n";
    let made = crate::tree::new_dir(&dir, "sha1", None).and_then(|()| crate::text_file(&dir.join("config"), clone));
    // Not about this Git. Still of this kind: a chat without a project goes on without Git.
    let made = made.map_err(|p| {
        let text = format!(
            "Savrion couldn't try out Git in {}, because it can't write in its own folder. Is the disk full?",
            user.display()
        );
        problem(ProblemKind::GitMissing, &text, p.detail)
    });
    let said = made.and_then(|()| {
        git.env("GIT_DIR", &dir)
            .env("GIT_ALLOW_PROTOCOL", "none")
            .args(["pack-objects", "--stdout", "-q"])
            .input(object)
            .run()
    });
    let _ = std::fs::remove_dir_all(&dir);
    let said = said?;
    // In English on every computer: `Run::new` says so.
    let says = |start: &str, end: &str| said.err.lines().any(|l| l.starts_with(start) && l.ends_with(end));
    Ok(match said.code {
        0 => None,
        _ if says("warning: lazy fetching disabled", "") => Some(true),
        _ if says("fatal: transport 'file'", "not allowed") => Some(false),
        _ => None,
    })
}

impl Programs {
    /// Never fails: without Git, Savrion still works for chats without a project. Every call then says what is missing, and
    /// looks again, so it works right after Git is installed.
    pub fn new(empty: PathBuf) -> Programs {
        Programs { found: Mutex::default(), refused: Mutex::default(), empty }
    }

    /// If there is a Git that Savrion can work with.
    pub fn ready(&self) -> Result<(), Problem> {
        self.get().map(drop)
    }

    fn get(&self) -> Result<Found, Problem> {
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        // An update of Git can have moved it, and another version can have come in its place.
        if let Some(it) = found.as_ref().filter(|f| f.still_there()) {
            return Ok(it.clone());
        }
        *found = None;
        let new = self.look()?;
        Ok(found.insert(new).clone())
    }

    /// If what came in this version is there. Without Git too: then the call itself will say so.
    pub fn at_least(&self, major: u32, minor: u32) -> bool {
        self.get().map_or(true, |f| f.version >= (major, minor, 0))
    }

    /// What this one writes must still be there after a crash of the whole computer. `what`: the parts, for `core.fsync`. An
    /// older Git doesn't know that setting and says nothing about it. A newer one warns about the old name.
    pub fn lasting<'a>(&self, run: Run<'a>, what: &str) -> Run<'a> {
        if self.at_least(2, 36) { run.set("core.fsync", what) } else { run.set("core.fsyncObjectFiles", "true") }
    }

    /// `ask`: if it stays offline. That writes on the disk, and somebody without a good Git gets here every few seconds.
    fn updated(
        &self,
        user: &Path,
        says: &str,
        ask: impl FnOnce() -> Result<Option<bool>, Problem>,
    ) -> Result<(), Problem> {
        let mut refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        let this = (user.to_path_buf(), stamp(user), says.to_string());
        if refused.as_ref() != Some(&this) {
            match ask()? {
                Some(true) => return Ok(()),
                Some(false) => *refused = Some(this),
                None => {
                    let text = format!(
                        "Savrion couldn't try out Git in {}. Check again, or install Git 2.45.1 or newer.",
                        user.display()
                    );
                    return Err(problem(ProblemKind::GitMissing, &text, None));
                }
            }
        }
        Err(not_updated(user, says))
    }

    fn look(&self) -> Result<Found, Problem> {
        // Never one in a folder of an agent.
        let user = if without() { None } else { computer::git() };
        let Some(user) = user else {
            let text = "Git isn't installed on this computer. Savrion needs it for projects.";
            return Err(problem(ProblemKind::GitMissing, text, None));
        };
        let home = self.empty.parent().unwrap_or(&self.empty);
        let says = Run::new(Ok(&user), home, &self.empty).args(["version"]).text()?;
        let mut version = check_version(&user, &says)?;
        if version < (2, 45, 1) {
            // The answer doesn't depend on settings, but one that is too new for this Git would stop it.
            let git = Run::new(Ok(&user), home, &self.empty).env("GIT_CONFIG_GLOBAL", &self.empty);
            let git = git.env("GIT_CONFIG_NOSYSTEM", "1");
            self.updated(&user, &says, || stays_offline(git, &user, home))?;
        }
        let path = Run::new(Ok(&user), home, &self.empty).args(["--exec-path"]).text()?;
        let own = PathBuf::from(path.trim()).join(if cfg!(windows) { "git.exe" } else { "git" });
        let own = if own.is_file() && computer::allowed(&own) { own } else { user.clone() };
        // For tests: a new Git that is used like an older one.
        if let Some(as_old) = std::env::var("SAVRION_GIT_AS").ok().and_then(|v| {
            let (a, b) = v.split_once('.')?;
            Some((a.parse().ok()?, b.parse().ok()?, 0))
        }) {
            version = version.min(as_old);
        }
        Ok(Found::new(user, own, version))
    }

    /// In the user's own repository, with the user's own settings. Programs for files that only the repository itself
    /// names aren't started.
    ///
    /// In a folder with a `.git` it stays there: the files are the ones in this folder, whatever the settings say, and also
    /// when they change just before the call. Without the second line a `.git` that isn't one leads to a folder above.
    pub fn user(&self, cwd: &Path) -> Run<'static> {
        let run = self.as_set(cwd);
        match cwd.parent() {
            _ if !crate::above::has(cwd) => run,
            None => run.env("GIT_WORK_TREE", "."),
            Some(up) => run.env("GIT_WORK_TREE", ".").env("GIT_CEILING_DIRECTORIES", up),
        }
    }

    /// The same, but the settings say where the files are. Only to ask for that.
    pub fn as_set(&self, cwd: &Path) -> Run<'static> {
        let run = Run::new(self.get().as_ref().map(|f| f.user.as_path()), cwd, &self.empty);
        Run { users: true, ..run }
    }

    /// The programs that only this repository names, so that don't run.
    pub fn planted(&self, cwd: &Path) -> Result<Planted, Problem> {
        self.ready()?;
        planted::ask(&self.user(cwd).c)
    }

    /// Everywhere else. The settings of the user and of the computer don't count here, because they can name programs, such
    /// as filters, that a file of an agent could then start.
    pub fn own(&self, cwd: &Path) -> Run<'static> {
        let windows = cfg!(windows);
        let ignore_case = windows || cfg!(target_os = "macos");
        Run::new(self.get().as_ref().map(|f| f.own.as_path()), cwd, &self.empty)
            .env("GIT_CONFIG_GLOBAL", &self.empty)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Savrion")
            .env("GIT_AUTHOR_EMAIL", "savrion@localhost")
            .env("GIT_COMMITTER_NAME", "Savrion")
            .env("GIT_COMMITTER_EMAIL", "savrion@localhost")
            .set("core.fscache", "true")
            .set("core.safecrlf", "false")
            .set("core.filemode", if windows { "false" } else { "true" })
            .set("core.ignorecase", if ignore_case { "true" } else { "false" })
    }
}

pub struct Run<'a> {
    c: Command,
    hold: Option<&'a Hold>,
    input: Option<Vec<u8>>,
    what: String,
    /// Why it can't start: there is no Git.
    missing: Option<Problem>,
    /// It ends when Git says nothing for this long.
    silent: Option<Duration>,
    /// In the user's own repository.
    users: bool,
    /// Asked before, so that nothing has to happen between this call and what came before it.
    known: Option<Planted>,
    /// The filters that don't run in this call, but had to when a file needs one.
    off: BTreeSet<String>,
}

pub struct Out {
    pub code: i32,
    pub out: Vec<u8>,
    pub err: String,
}

impl<'a> Run<'a> {
    fn new(exe: Result<&Path, &Problem>, cwd: &Path, no_hooks: &Path) -> Run<'static> {
        let mut c = sys::command(exe.unwrap_or(Path::new("git")));
        let missing = exe.err().cloned();
        for (name, _) in std::env::vars_os() {
            let name = name.to_string_lossy().to_uppercase();
            let config = ["GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM", "GIT_CONFIG_NOSYSTEM"].contains(&name.as_str());
            if name.starts_with("GIT_") && !config {
                c.env_remove(name);
            }
        }
        c.current_dir(cwd)
            .env("LC_ALL", "C")
            // Never ask, never go to the internet, and write nothing in the user's repository while only looking.
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_REPLACE_OBJECTS", "1");
        c.arg("--no-pager");
        c.args(ALWAYS.iter().flat_map(|s| ["-c", s]));
        // Hooks from a folder that can't exist, because it's a file.
        let (what, off) = (String::new(), BTreeSet::new());
        Run { c, hold: None, input: None, what, missing, silent: None, users: false, known: None, off }
            .set("core.hooksPath", &no_hooks.to_string_lossy())
    }

    pub fn env(mut self, name: &str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        self.c.env(name, value);
        self
    }

    /// For what makes a new folder, such as a clone: then the fixed folder of [`Programs::user`] means something else.
    pub fn anywhere(mut self) -> Self {
        self.c.env_remove("GIT_WORK_TREE").env_remove("GIT_CEILING_DIRECTORIES");
        self
    }

    pub fn cwd(mut self, dir: &Path) -> Self {
        self.c.current_dir(dir);
        self
    }

    /// One setting, only for this call. Before `args`.
    pub fn set(mut self, name: &str, value: &str) -> Self {
        self.c.args(["-c", &format!("{name}={value}")]);
        self
    }

    pub fn args<S: AsRef<std::ffi::OsStr>>(mut self, args: impl IntoIterator<Item = S>) -> Self {
        for a in args {
            self.what += " ";
            self.what += &a.as_ref().to_string_lossy();
            self.c.arg(a);
        }
        self
    }

    pub fn arg(self, path: &Path) -> Self {
        self.args([path])
    }

    /// What [`Programs::planted`] gave here.
    pub fn knowing(mut self, found: Planted) -> Self {
        self.known = Some(found);
        self
    }

    pub fn hold<'b>(self, hold: &'b Hold) -> Run<'b> {
        Run {
            hold: Some(hold),
            c: self.c,
            input: self.input,
            what: self.what,
            missing: self.missing,
            silent: self.silent,
            users: self.users,
            known: self.known,
            off: self.off,
        }
    }

    /// For a Git that goes to the internet: when it says nothing for so long, it's ended with all that it started. Only
    /// with `--progress`, or for something short: else silence says nothing.
    pub fn silent(mut self, most: Duration) -> Self {
        self.silent = Some(most);
        self
    }

    pub fn input(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.input = Some(bytes.into());
        self
    }

    /// Names as Git wants them with `-z --stdin`.
    pub fn names<S: AsRef<str>>(self, names: impl IntoIterator<Item = S>) -> Self {
        let mut all = Vec::new();
        for n in names {
            all.extend_from_slice(n.as_ref().as_bytes());
            all.push(0);
        }
        self.input(all)
    }

    fn told(&self, name: &str) -> Option<PathBuf> {
        self.c.get_envs().find(|e| e.0 == name).and_then(|e| e.1).map(PathBuf::from)
    }

    /// Which locks are there before it starts, when it can make one.
    fn before(&self) -> Option<Before> {
        let cwd = self.c.get_current_dir().unwrap_or(Path::new("."));
        let writes = self.missing.is_none() && locks::writes(&self.what);
        writes.then(|| Before::new(&self.what, cwd, |name| self.told(name)))
    }

    /// The settings go in the environment: there a name can have an `=` in it.
    fn without_planted(&mut self) -> Result<(), Problem> {
        let writing = locks::writes(&self.what) && !self.what.starts_with(" config ");
        if !self.users || (!planted::can(&self.what) && !writing) {
            return Ok(());
        }
        let found = match self.known.take() {
            Some(found) => found,
            None => planted::ask(&self.c)?,
        };
        // Git then stops at the first file that needs the filter, instead of saving the wrong bytes. Where nothing is
        // saved, it would only be in the way.
        let needs = planted::needs_filters(&self.what);
        let required = found.filters.iter().map(|f| (format!("filter.{f}.required"), needs.to_string()));
        // With it, `git log` starts the `gpg.program` of the repository.
        let signed = ("log.showSignature".to_string(), "false".to_string());
        // With it, `git diff` saves the list of files again, and that starts the hook `post-index-change`.
        let fresh = ("diff.autoRefreshIndex".to_string(), "false".to_string());
        let all: Vec<(String, String)> = found.instead.into_iter().chain(required).chain([signed, fresh]).collect();
        // Address::tell may already have supplied host-specific settings.
        let offset = self.told("GIT_CONFIG_COUNT").and_then(|v| v.to_str()?.parse::<usize>().ok()).unwrap_or(0);
        self.c.env("GIT_CONFIG_COUNT", (offset + all.len()).to_string());
        for (n, (key, value)) in all.iter().enumerate() {
            let n = offset + n;
            self.c.env(format!("GIT_CONFIG_KEY_{n}"), key).env(format!("GIT_CONFIG_VALUE_{n}"), value);
        }
        if needs {
            self.off = found.filters;
        }
        Ok(())
    }

    fn start(&mut self) -> Result<(Child, Ours), Problem> {
        if let Some(p) = self.missing.take() {
            return Err(p);
        }
        // Transfers between the project and our own copies only use file paths.
        // A URL rewrite in a project must not turn them into network calls.
        if self.what.starts_with(" fetch ") && self.told("GIT_CONFIG_COUNT").is_none() {
            self.c.env("GIT_ALLOW_PROTOCOL", "file");
        }
        self.without_planted()?;
        let failed = |e: std::io::Error| problem(ProblemKind::Git, "Git can't be started.", Some(e.to_string()));
        self.c.stdin(if self.input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped());
        match self.hold {
            Some(h) => {
                let mut f = &h.file;
                f.set_len(0).and_then(|()| f.rewind()).map_err(failed)?;
                self.c.stderr(h.file.try_clone().map_err(failed)?);
            }
            None => drop(self.c.stderr(Stdio::piped())),
        }
        // Every cancellation below addresses only the group led by this Git.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut self.c, 0);
        let child = self.c.spawn().map_err(failed)?;
        let cwd = self.c.get_current_dir().unwrap_or(Path::new("."));
        let dir = self.told("GIT_DIR").map_or(cwd.to_path_buf(), |d| cwd.join(d));
        let ours = Ours::new(child.id(), dir, locks::writes(&self.what));
        Ok((child, ours))
    }

    /// Reserve HEAD and its branch before reading the index. An explicit transaction
    /// aborts on EOF, including when the engine dies during checkout.
    pub(crate) fn advance(
        self,
        old: &str,
        new: &str,
        checkout: impl FnOnce() -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let mut run = self.args(["update-ref", "-m", "Savrion: merge", "--stdin"]).input(Vec::new());
        let hold = run.hold.expect("the project stays locked during checkout");
        let before = run.before();
        let (mut child, ours) = run.start()?;
        let going = wait::git(&child, &run.what, run.c.get_current_dir());
        let mut input = child.stdin.take().expect("piped input");
        let mut output = std::io::BufReader::new(child.stdout.take().expect("piped output"));
        let busy = |e: std::io::Error| {
            let mut reason = String::new();
            let mut file = &hold.file;
            let _ = file.rewind().and_then(|()| file.read_to_string(&mut reason));
            problem(
                ProblemKind::FolderBusy,
                "Git couldn't reserve or update this branch. Try merging again.",
                Some(if reason.is_empty() { e.to_string() } else { reason }),
            )
        };
        let mut step = |command: &str, expected: &str| {
            writeln!(input, "{command}").map_err(busy)?;
            let mut answer = String::new();
            std::io::BufRead::read_line(&mut output, &mut answer).map_err(busy)?;
            if answer.trim_end() != expected {
                return Err(busy(std::io::Error::other("Git stopped during the merge.")));
            }
            Ok(())
        };
        let result = (|| {
            step("start", "start: ok")?;
            step(&format!("update HEAD {new} {old}\nupdate ORIG_HEAD {old}\nprepare"), "prepare: ok")?;
            going.check()?;
            checkout()?;
            going.check()?;
            step("commit", "commit: ok")
        })();
        drop(input);
        let end = going.wait(&mut child, None);
        drop(ours);
        going.ended().map_err(|why| tidy(before, why))?;
        result?;
        if !end.map_err(busy)?.success() {
            return Err(busy(std::io::Error::other("Git couldn't finish the merge.")));
        }
        Ok(())
    }

    /// Runs it and gives everything it said. An error only when it can't be started.
    pub fn run(self) -> Result<Out, Problem> {
        let mut out = Vec::new();
        let (code, err) = self.stream(|o| o.read_to_end(&mut out).map(drop))?;
        Ok(Out { code, out, err })
    }

    /// Lets `read` take the output while it comes. Gives the exit code and the errors.
    pub fn stream(mut self, read: impl FnOnce(&mut dyn Read) -> std::io::Result<()>) -> Result<(i32, String), Problem> {
        let before = self.before();
        let (mut child, ours) = self.start()?;
        let going = wait::git(&child, &self.what, self.c.get_current_dir());
        let input = self.input.take();
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (heard, pid) = (Heard::default(), child.id());
        let (hold, most) = (self.hold, self.silent);
        // All at the same time, or one full pipe makes everyone wait for each other.
        let (read, mut err, end) = std::thread::scope(|s| {
            if let Some(most) = most {
                let heard = &heard;
                s.spawn(move || heard.until_silent(most, pid, hold));
            }
            s.spawn(move || {
                if let (Some(mut i), Some(bytes)) = (stdin, input) {
                    // Git may stop before it has read everything. Its exit code says the rest.
                    let _ = i.write_all(&bytes);
                }
            });
            let said = &heard.said;
            let err = s.spawn(move || {
                let mut text = Vec::new();
                stderr.map(|e| Counted { of: e, said }.read_to_end(&mut text));
                text
            });
            let read = stdout.map_or(Ok(()), |o| read(&mut Counted { of: o, said }));
            let err = err.join().unwrap_or_default();
            let end = going.wait(&mut child, most.map(|_| &heard.over));
            (read, err, end)
        });
        drop(ours);
        if heard.late.load(Ordering::Relaxed) {
            return Err(tidy(before, no_answer(most.unwrap_or_default())));
        }
        going.ended().map_err(|p| tidy(before, p))?;
        let failed = |e: std::io::Error| problem(ProblemKind::Git, "Git stopped halfway.", Some(e.to_string()));
        read.map_err(failed)?;
        let code = end.map_err(failed)?.code().unwrap_or(-1);
        if let Some(h) = self.hold {
            let mut f = &h.file;
            f.rewind().and_then(|()| f.read_to_end(&mut err)).map_err(failed)?;
        }
        let err = String::from_utf8_lossy(&err).trim().to_string();
        let without =
            |f: &&String| err.contains(&format!("filter '{f}' failed")) || err.contains(&format!("filter {f} failed"));
        if let Some(name) = self.off.iter().find(without).filter(|_| code != 0) {
            return Err(planted::stopped(name, &[]));
        }
        // How far it was isn't an error.
        Ok((code, if most.is_some() { without_progress(&err) } else { err }))
    }

    /// Runs it while `write` gives it what it reads. What it says itself isn't kept, only its errors.
    pub fn feed(mut self, write: impl FnOnce(&mut dyn Write) -> std::io::Result<()>) -> Result<(i32, String), Problem> {
        self.input = Some(vec![]);
        let before = self.before();
        let (mut child, ours) = self.start()?;
        let going = wait::git(&child, &self.what, self.c.get_current_dir());
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (wrote, mut err) = std::thread::scope(|s| {
            s.spawn(move || stdout.map(|mut o| std::io::copy(&mut o, &mut std::io::sink())));
            let err = s.spawn(move || {
                let mut text = Vec::new();
                stderr.map(|mut e| e.read_to_end(&mut text));
                text
            });
            // Its end is only there once we let go of it.
            let wrote = stdin.map_or(Ok(()), |mut i| write(&mut i));
            (wrote, err.join().unwrap_or_default())
        });
        let failed = |e: std::io::Error| problem(ProblemKind::Git, "Git stopped halfway.", Some(e.to_string()));
        let end = going.wait(&mut child, None);
        drop(ours);
        going.ended().map_err(|p| tidy(before, p))?;
        let code = end.map_err(failed)?.code().unwrap_or(-1);
        if let Some(h) = self.hold {
            let mut f = &h.file;
            f.rewind().and_then(|()| f.read_to_end(&mut err)).map_err(failed)?;
        }
        let err = String::from_utf8_lossy(&err).trim().to_string();
        // When Git gave up, its own words say why and not that the pipe broke.
        if code == 0 || err.is_empty() {
            wrote.map_err(failed)?;
        }
        Ok((code, err))
    }

    /// Runs it while `line` hears each line Git writes about what it does (also lines it ends with `\r`). `stop` ends it
    /// halfway. Gives the exit code, -1 when stopped, and the last of what it said.
    pub fn watch(mut self, stop: &AtomicBool, mut line: impl FnMut(&str)) -> Result<(i32, String), Problem> {
        self.hold = None;
        let before = self.before();
        let (mut child, ours) = self.start()?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            stdout.map(|mut o| std::io::copy(&mut o, &mut std::io::sink()));
        });
        std::thread::spawn(move || {
            let Some(mut e) = stderr else { return };
            let (mut buf, mut part) = ([0u8; 4096], Vec::new());
            while let Ok(n @ 1..) = e.read(&mut buf) {
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !part.is_empty() && tx.send(String::from_utf8_lossy(&part).into_owned()).is_err() {
                            return;
                        }
                        part.clear();
                    } else {
                        part.push(b);
                    }
                }
            }
            if !part.is_empty() {
                let _ = tx.send(String::from_utf8_lossy(&part).into_owned());
            }
        });
        let failed = |e: std::io::Error| problem(ProblemKind::Git, "Git stopped halfway.", Some(e.to_string()));
        let mut said: Vec<String> = Vec::new();
        let mut hear = |l: String, said: &mut Vec<String>| {
            line(&l);
            said.push(l);
            if said.len() > 20 {
                said.remove(0);
            }
        };
        let mut last = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(l) => {
                    last = Instant::now();
                    hear(l, &mut said)
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            let late = self.silent.filter(|most| last.elapsed() > *most);
            if stop.load(Ordering::Relaxed) || late.is_some() {
                let began = Instant::now();
                let tree = others::Tree::of(child.id());
                let asked = others::gently(child.id());
                while asked && began.elapsed() < wait::PATIENCE && (tree.runs() || matches!(child.try_wait(), Ok(None)))
                {
                    std::thread::sleep(Duration::from_millis(20));
                }
                // Unix must keep the group leader unreaped until its helpers have been stopped too.
                if cfg!(unix) || !matches!(child.try_wait(), Ok(Some(_))) {
                    sys::end_all(&mut child);
                    let _ = child.wait();
                }
                tree.end();
                drop(ours);
                if let Some(most) = late {
                    return Err(tidy(before, no_answer(most)));
                }
                let after = tidy(before, problem(ProblemKind::Other, "You stopped this.", None));
                // Only a lock that has to stay has a detail.
                return if after.detail.is_none() { Ok((-1, said.join("\n"))) } else { Err(after) };
            }
        }
        let code = child.wait().map_err(failed)?.code().unwrap_or(-1);
        Ok((code, said.join("\n")))
    }

    /// The output, or a Problem when Git says it went wrong.
    pub fn ok(self) -> Result<Vec<u8>, Problem> {
        let what = self.what.clone();
        let out = self.run()?;
        if out.code == 0 { Ok(out.out) } else { Err(failed(&what, &out)) }
    }

    pub fn text(self) -> Result<String, Problem> {
        Ok(String::from_utf8_lossy(&self.ok()?).trim().to_string())
    }

    /// A list that Git gave with `-z`.
    pub fn list(self) -> Result<Vec<String>, Problem> {
        Ok(split(&self.ok()?))
    }
}

/// How long a Git that goes to the internet may say nothing. GitHub itself ends a connection sooner than this, so it's only
/// for what hangs for good: a program for the sign-in that waits for someone, a VPN that swallows everything.
/// `SAVRION_SILENT` (milliseconds) is for tests.
pub(crate) fn patience() -> Duration {
    let said = std::env::var("SAVRION_SILENT").ok().and_then(|s| s.parse().ok());
    Duration::from_millis(said.unwrap_or(180_000))
}

fn no_answer(most: Duration) -> Problem {
    let long = match most.as_secs() {
        s @ 0..=90 => format!("{} seconds", s.max(1)),
        s => format!("{} minutes", s.div_ceil(60)),
    };
    let text = format!(
        "Git got no answer for {long}, so Savrion ended it. Check your internet connection or VPN, then try again."
    );
    problem(ProblemKind::Offline, &text, None)
}

/// If a Git still says something.
#[derive(Default)]
struct Heard {
    /// How many bytes came.
    said: AtomicU64,
    over: Mutex<bool>,
    /// It was ended, because nothing came for too long.
    late: AtomicBool,
}

struct Counted<'a, R> {
    of: R,
    said: &'a AtomicU64,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let n = self.of.read(to)?;
        self.said.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl Heard {
    /// Until it's over, or ended here. The process isn't waited for before `over`, so nobody else gets its number.
    fn until_silent(&self, most: Duration, pid: u32, hold: Option<&Hold>) {
        // With a hold its errors go to that file.
        let file = || hold.and_then(|h| h.file.metadata().ok()).map_or(0, |m| m.len());
        let (mut was, mut last) = ((0, 0), Instant::now());
        while !*self.over.lock().unwrap_or_else(PoisonError::into_inner) {
            std::thread::sleep(Duration::from_millis(50));
            let now = (self.said.load(Ordering::Relaxed), file());
            if now != was {
                (was, last) = (now, Instant::now());
            } else if last.elapsed() >= most {
                let over = self.over.lock().unwrap_or_else(PoisonError::into_inner);
                if !*over {
                    self.late.store(true, Ordering::Relaxed);
                    end(pid);
                }
                return;
            }
        }
    }
}

/// Git and all that it started. It gets a moment to take its locks away itself. Something that it started can hold on to
/// its output, so that has to go too.
fn end(pid: u32) {
    let (began, tree) = (Instant::now(), others::Tree::of(pid));
    if others::gently(pid) {
        while began.elapsed() < wait::PATIENCE && tree.runs() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    sys::end_tree(pid);
    tree.end();
}

fn without_progress(err: &str) -> String {
    let says = |l: &str| !l.trim().is_empty() && !PROGRESS.iter().any(|p| l.contains(p));
    err.split(['\n', '\r']).filter(|l| says(l)).collect::<Vec<_>>().join("\n")
}

/// What Git says while it's busy with a fetch or a push.
const PROGRESS: [&str; 9] = [
    "Enumerating objects:",
    "Counting objects:",
    "Compressing objects:",
    "Receiving objects:",
    "Unpacking objects:",
    "Writing objects:",
    "Resolving deltas:",
    "Delta compression using",
    "Total ",
];

/// Two things at the same time. Most of the time of a small question goes into starting `git`.
pub fn both<A: Send, B: Send>(
    a: impl FnOnce() -> Result<A, Problem>,
    b: impl FnOnce() -> Result<B, Problem> + Send,
) -> Result<(A, B), Problem> {
    let here = wait::now();
    let (a, b) = std::thread::scope(|s| {
        let b = s.spawn(|| wait::during(here, b));
        (a(), b.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
    });
    Ok((a?, b?))
}

fn tidy(before: Option<Before>, why: Problem) -> Problem {
    match before {
        Some(b) => b.tidy(why),
        None => why,
    }
}

pub fn split(out: &[u8]) -> Vec<String> {
    out.split(|b| *b == 0).filter(|n| !n.is_empty()).map(|n| String::from_utf8_lossy(n).into_owned()).collect()
}

pub fn failed(what: &str, out: &Out) -> Problem {
    let e = &out.err;
    let (kind, text) = if e.contains("dubious ownership") {
        (ProblemKind::GitUntrusted, "Git doesn't trust this folder, because another Windows account owns it.")
    } else if e.contains("No space left") || e.contains("ENOSPC") {
        (ProblemKind::Other, "The disk is full.")
    } else if e.contains(".lock': File exists") {
        (ProblemKind::FolderBusy, "Git is busy in this folder. Try again in a moment.")
    } else if ["Permission denied", "unable to unlink", "Invalid argument", "Device or resource busy"]
        .iter()
        .any(|t| e.contains(t))
    {
        (ProblemKind::FolderBusy, "A file is open in another program. Close it and try again.")
    } else {
        (ProblemKind::Git, "Git couldn't do this.")
    };
    // Git says `open("the name"): Permission denied`.
    let name = e.split_once("open(\"").and_then(|(_, rest)| rest.split_once("\")")).map(|(name, _)| name);
    let text = match name.filter(|_| kind == ProblemKind::FolderBusy) {
        Some(name) => format!("{name} is open in another program. Close it and try again."),
        None => text.to_string(),
    };
    problem(kind, &text, Some(format!("git{what}\nexit code {}\n{e}", out.code)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window has words of its own for a Git that can't be used, and knows it by this.
    #[track_caller]
    fn names_the_git(p: &Problem, says: &str, exe: &Path) {
        assert_eq!(p.kind, ProblemKind::GitMissing);
        assert!(p.text.contains(exe.to_str().unwrap()), "{p:?}");
        let mut lines = p.detail.as_ref().unwrap().lines();
        assert_eq!((lines.next(), lines.next()), (Some(says), exe.to_str()));
    }

    #[test]
    fn git_version_for_projects_reports_the_first_git_on_path() {
        let exe = Path::new(r"C:\Older Git\cmd\git.exe");
        let check = |version: &str| check_version(exe, &format!("git version {version}"));
        for (version, is) in [
            ("2.34.1", (2, 34, 1)),
            ("2.39.5 (Apple Git-154)", (2, 39, 5)),
            ("2.45.0.windows.1", (2, 45, 0)),
            ("2.45.GIT", (2, 45, 0)),
            ("2.45.1.windows.1", (2, 45, 1)),
            ("3.0.0", (3, 0, 0)),
        ] {
            assert_eq!(check(version).unwrap(), is);
        }
        for version in ["2.33.8", "2.4.11", "1.99.0", "unknown", "broken.56.0"] {
            let p = check(version).unwrap_err();
            names_the_git(&p, &format!("git version {version}"), exe);
            assert!(p.text.contains("2.34") && p.text.contains("PATH"));
        }
    }

    #[test]
    fn a_git_without_its_security_update_says_what_to_do() {
        let (exe, says) = (Path::new("/usr/bin/git"), "git version 2.43.0");
        let p = not_updated(exe, says);
        names_the_git(&p, says, exe);
        // `ui/src/oldgit.ts` knows by these two words that this Git isn't too old.
        assert!(p.text.contains("security update") && p.text.contains("2.45.1"));
    }

    #[test]
    fn git_itself_is_asked_if_it_stays_offline() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty");
        std::fs::write(&empty, "").unwrap();
        let git = computer::git().unwrap();
        let ask = || Run::new(Ok(&git), dir.path(), &empty);
        let old = std::env::var_os("SAVRION_TEST_OLD_GIT").is_some();
        assert_eq!(stays_offline(ask(), &git, dir.path()).unwrap(), Some(!old));
        // How every Git without the switch behaves.
        let without = ask().env("GIT_NO_LAZY_FETCH", "0");
        assert_eq!(stays_offline(without, &git, dir.path()).unwrap(), Some(false));
        // It stops before it comes to the point, as at a setting of a newer Git.
        let stops = ask().set("pack.allowPackReuse", "something newer");
        assert_eq!(stays_offline(stops, &git, dir.path()).unwrap(), None);
        assert_eq!(std::fs::read_dir(dir.path().join("trash")).unwrap().count(), 0, "nothing is left behind");
        assert_eq!(Programs::new(empty).ready().map_err(|p| p.kind).err(), old.then_some(ProblemKind::GitMissing));
    }

    #[test]
    fn a_git_that_cant_be_tried_out_isnt_called_old() {
        let dir = tempfile::tempdir().unwrap();
        let (empty, git) = (dir.path().join("empty"), computer::git().unwrap());
        std::fs::write(&empty, "").unwrap();
        // Nothing can be made in a file.
        std::fs::write(dir.path().join("trash"), "").unwrap();
        let p = stays_offline(Run::new(Ok(&git), dir.path(), &empty), &git, dir.path()).unwrap_err();
        assert_eq!(p.kind, ProblemKind::GitMissing);
        assert!(p.text.contains("can't write") && !p.text.contains("update"), "{p:?}");
        assert!(!p.detail.unwrap_or_default().starts_with("git version"));
    }

    #[test]
    fn a_refused_git_is_asked_again_when_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (git, other) = (dir.path().join("git"), dir.path().join("other"));
        for file in [&git, &other] {
            std::fs::write(file, "old").unwrap();
        }
        let programs = Programs::new(dir.path().join("empty"));
        let asked = std::cell::Cell::new(0);
        let look = |git: &Path, says: &str, good: Option<bool>| {
            let said = programs.updated(git, says, || {
                asked.set(asked.get() + 1);
                Ok(good)
            });
            (said.is_ok(), asked.take())
        };
        // An answer that says nothing isn't remembered.
        assert_eq!(look(&git, "2.43.0", None), (false, 1));
        assert_eq!(look(&git, "2.43.0", Some(false)), (false, 1));
        assert_eq!(look(&git, "2.43.0", Some(true)), (false, 0));
        assert_eq!(look(&other, "2.43.0", Some(false)), (false, 1));
        assert_eq!(look(&other, "2.44.0", Some(false)), (false, 1));
        // An update that keeps the number.
        std::fs::write(&other, "repaired").unwrap();
        assert_eq!(look(&other, "2.44.0", Some(true)), (true, 1));
    }

    #[test]
    fn another_git_in_the_same_place_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let (user, own) = (dir.path().join("user"), dir.path().join("own"));
        for file in [&user, &own] {
            std::fs::write(file, "one").unwrap();
        }
        let found = Found::new(user, own.clone(), (2, 50, 0));
        assert!(found.still_there());
        std::fs::write(&own, "another").unwrap();
        assert!(!found.still_there());
        std::fs::remove_file(own).unwrap();
        assert!(!found.still_there());
    }
}
