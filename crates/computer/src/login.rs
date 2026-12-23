//! Where the user's own terminal finds programs, on a Mac and on Linux. A program that starts from the Dock or a menu gets
//! a short PATH: Homebrew, nvm, fnm, mise and the like only add theirs in the settings of the user's shell. So the shell of
//! the user is asked once for its PATH, and again when those settings changed.
//!
//! The settings of a shell can be slow, ask something, print things, start a tmux or never end. So nobody waits for it but
//! [`settle`], and that not for long. It gets no keyboard, no screen and no terminal, it runs in the home folder, and after
//! [`LIMIT`] it's ended with all it started. Only what is between our two marks is read, and nothing it says is kept or logged.

use crate::programs::{allowed, kept_out, runs};
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// So long the settings of a shell may take. Some do take seconds.
const LIMIT: Duration = Duration::from_secs(20);
/// So long somebody waits for them. What comes later still counts, from then on.
const PATIENCE: Duration = Duration::from_secs(5);
/// A shell that gave no answer is asked again after this, also when nothing changed.
const AGAIN: Duration = Duration::from_secs(600);

/// `/bin/sh` prints it, because every shell writes its PATH in another way, but all of them give it along like this. The
/// marks aren't written here as they come out, so a shell that prints its commands says nothing.
const ASK: &str = r#"/bin/sh -c 'printf "\n%s-PATH<%s>PATH-%s\n" SAVRION "$PATH" SAVRION'"#;
const FROM: &[u8] = b"SAVRION-PATH<";
const TO: &[u8] = b">PATH-SAVRION";

struct Login {
    /// Nothing is asked before [`begin`].
    begun: bool,
    /// Begun, but nobody needed a program yet. See [`begin`].
    waits: bool,
    /// Since when a shell is busy.
    busy: Option<Instant>,
    /// When it was asked last, and how its settings were then.
    asked: Option<(Instant, Settings)>,
    folders: Option<Vec<PathBuf>>,
    turn: u32,
}

static LOGIN: Mutex<Login> =
    Mutex::new(Login { begun: false, waits: false, busy: None, asked: None, folders: None, turn: 0 });
static SAID: Condvar = Condvar::new();

fn login() -> MutexGuard<'static, Login> {
    LOGIN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From now on the shell of the user can be asked. Once, by a program that goes on for a while. It isn't asked yet: its
/// settings can keep a processor busy just while the window opens. The first one that needs a program asks it ([`now`]).
pub fn begin() {
    let mut l = login();
    (l.begun, l.waits) = (true, true);
}

/// Somebody needs a program, so it's asked at once if it wasn't yet. After that the same as [`again`]. Doesn't wait.
pub fn now() {
    login().waits = false;
    again();
}

/// Asks once more when the settings of a shell changed, as an installer does. Doesn't wait.
pub fn again() {
    let mut l = login();
    if !l.begun || l.waits || l.busy.is_some() {
        return;
    }
    let Some(home) = home() else { return };
    let now = settings(&home);
    if let Some((when, was)) = &l.asked
        && *was == now
        && (l.folders.is_some() || when.elapsed() < AGAIN)
    {
        return;
    }
    let Some(shell) = shell() else { return };
    let began = Instant::now();
    l.asked = Some((began, now));
    let ask = move || {
        let answer = ask(&shell, &home, LIMIT, &[]);
        let after = settings(&home);
        let mut l = login();
        l.busy = None;
        // One that says nothing can still have changed its own settings. That is no reason to ask it again.
        if answer.is_none()
            && let Some((_, was)) = &mut l.asked
        {
            *was = after;
        }
        // Without an answer, the one before still counts.
        if answer.is_some() && answer != l.folders {
            l.folders = answer;
            l.turn += 1;
        }
        drop(l);
        SAID.notify_all();
    };
    if std::thread::Builder::new().name("login shell".into()).stack_size(256 << 10).spawn(ask).is_ok() {
        l.busy = Some(began);
    }
}

/// Waits until the shell that is asked now has answered, for [`PATIENCE`] at most. Never call it where a window waits.
pub fn settle() {
    if login().waits {
        now();
    }
    let mut l = login();
    while let Some(left) = l.busy.and_then(|since| PATIENCE.checked_sub(since.elapsed())) {
        l = SAID.wait_timeout(l, left.max(Duration::from_millis(1))).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// The shell is asked now and never answered before, so a program that isn't found can still be there.
/// Not for ever: one that is stuck on a dead network folder can't even be ended.
pub fn unsure() -> bool {
    let l = login();
    l.folders.is_none() && l.busy.is_some_and(|since| since.elapsed() < LIMIT + Duration::from_secs(2))
}

/// Goes up with each new answer.
pub fn turn() -> u32 {
    login().turn
}

/// PATH as a terminal of the user has it. None: nobody asked, so ours counts as it is.
pub fn folders(ours: &[PathBuf]) -> Option<Vec<PathBuf>> {
    let l = login();
    if !l.begun {
        return None;
    }
    let (shells, turn) = (l.folders.clone().unwrap_or_default(), l.turn);
    drop(l);
    // Dozens of programs are looked for in a row, and each would look at every folder again.
    type Last = (Instant, u32, usize, Vec<PathBuf>, Vec<PathBuf>);
    static LAST: Mutex<Option<Last>> = Mutex::new(None);
    let outs = kept_out();
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((when, t, o, own, all)) = &*last
        && (*t, *o) == (turn, outs)
        && own == ours
        && when.elapsed() < Duration::from_secs(1)
    {
        return Some(all.clone());
    }
    let term = std::env::var("TERM").unwrap_or_default();
    let terminal = !matches!(term.as_str(), "" | "dumb" | "linux" | "unknown");
    let usual = home().map_or(vec![], |home| usual(&home));
    let all = merged(ours, &shells, usual, terminal);
    *last = Some((Instant::now(), turn, outs, ours.to_vec(), all.clone()));
    Some(all)
}

/// Started in a terminal, the PATH of that terminal comes first: it can have more than the settings say, such as a Python
/// environment. Otherwise the order of the shell counts: with ours first, an old Node of the system would take the place of
/// the user's own. Nothing of a project comes in (`keep_out`), but what we had ourselves stays.
fn merged(ours: &[PathBuf], shells: &[PathBuf], usual: Vec<PathBuf>, terminal: bool) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = vec![];
    let mut add = |f: &PathBuf, own: bool| {
        if f.is_absolute() && !all.contains(f) && (own || allowed(f)) {
            all.push(f.clone());
        }
    };
    let (first, then) = if terminal { (ours, shells) } else { (shells, ours) };
    first.iter().chain(then).for_each(|f| add(f, ours.contains(f)));
    // One Node is enough, so only when the shell has none of its own by nvm.
    let nvm = |f: &Path| f.components().any(|c| c.as_os_str() == ".nvm" || c.as_os_str() == "nvm");
    let has = shells.iter().any(|f| nvm(f));
    let mut first = true;
    for f in usual {
        if !nvm(&f) || !has && std::mem::take(&mut first) {
            add(&f, false);
        }
    }
    all
}

/// Where programs are when the shell doesn't say it: its settings are broken, or too slow. Only what is there.
fn usual(home: &Path) -> Vec<PathBuf> {
    let brew: &[&str] =
        if cfg!(target_os = "macos") { &["/opt/homebrew/bin", "/usr/local/bin"] } else { &["/usr/local/bin"] };
    let own = [".local/bin", ".cargo/bin", ".bun/bin"].map(|f| home.join(f));
    let mut all: Vec<PathBuf> = brew.iter().map(PathBuf::from).chain(own).chain(managed(home)).collect();
    all.retain(|f| f.is_dir());
    all
}

/// Where version managers and an npm folder of one's own put commands, also those of a package from npm. A terminal has only
/// one of the versions of nvm in PATH: that one is first.
pub fn managed(home: &Path) -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let mut all = vec![
        home.join(".volta/bin"),
        home.join(".local/share/mise/shims"),
        home.join(".asdf/shims"),
        home.join(".npm-global/bin"),
        home.join(".local/share/fnm/aliases/default/bin"),
        home.join(".fnm/aliases/default/bin"),
    ];
    if cfg!(target_os = "macos") {
        all.push(home.join("Library/Application Support/fnm/aliases/default/bin"));
    }
    // The folder that is named first. What a variable says can be of another user, or old.
    let usual = home.join(".nvm");
    let named = var("NVM_DIR").filter(|f| *f != usual);
    all.extend(named.into_iter().chain([usual]).flat_map(|f| nvm_versions(&f)));
    all
}

/// The usual version first, and then from new to old.
fn nvm_versions(nvm: &Path) -> Vec<PathBuf> {
    let number = |name: &str| -> Option<Vec<u32>> {
        name.trim().trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect()
    };
    let entries = std::fs::read_dir(nvm.join("versions/node")).into_iter().flatten().flatten();
    let mut all: Vec<(Vec<u32>, PathBuf)> =
        entries.filter_map(|f| Some((number(f.file_name().to_str()?)?, f.path().join("bin")))).collect();
    // `22` or `v22.3.0`. A name such as `lts/*` is nearly always the newest.
    let wants = std::fs::read_to_string(nvm.join("alias/default")).ok().and_then(|t| number(&t));
    let usual = |v: &[u32]| wants.as_ref().is_some_and(|w| v.starts_with(w));
    all.sort_by(|(a, _), (b, _)| (usual(b), b).cmp(&(usual(a), a)));
    all.into_iter().map(|(_, bin)| bin).collect()
}

/// When each file was changed where shells and their installers keep settings. None: it isn't there.
type Settings = Vec<Option<SystemTime>>;

fn settings(home: &Path) -> Settings {
    let of_home = [
        ".zshenv",
        ".zprofile",
        ".zshrc",
        ".zlogin",
        ".profile",
        ".bash_profile",
        ".bash_login",
        ".bashrc",
        ".config/fish/config.fish",
        ".config/fish/conf.d",
        ".config/fish/fish_variables",
        ".nvm/alias/default",
        ".config/mise/config.toml",
        ".tool-versions",
    ];
    let of_all = ["/etc/paths", "/etc/paths.d", "/etc/profile", "/etc/profile.d", "/etc/environment", "/etc/shells"];
    let all = of_home.iter().map(|f| home.join(f)).chain(of_all.iter().map(PathBuf::from));
    all.map(|f| f.metadata().and_then(|m| m.modified()).ok()).collect()
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute())
}

/// The shell that the user chose: the one of their session, else that of their account. Only one that this computer lists as
/// a shell in `/etc/shells`, and nothing from a project.
pub fn shell() -> Option<PathBuf> {
    let listed = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    let session = std::env::var_os("SHELL").map(PathBuf::from);
    let usual: &[&str] = if cfg!(target_os = "macos") { &["/bin/zsh", "/bin/bash"] } else { &["/bin/bash", "/bin/sh"] };
    let known = |shell: &Path| usual.iter().any(|u| Path::new(u) == shell) || is_listed(&listed, shell);
    [session, of_account()]
        .into_iter()
        .flatten()
        .chain(usual.iter().map(PathBuf::from))
        .find(|s| known(s) && runs(s) && allowed(s) && !refuses(s))
}

fn is_listed(list: &str, shell: &Path) -> bool {
    shell.is_absolute() && list.lines().map(str::trim).any(|l| !l.starts_with('#') && Path::new(l) == shell)
}

/// What an account gets that may not sign in.
fn refuses(shell: &Path) -> bool {
    matches!(name(shell), "false" | "nologin" | "true")
}

fn name(shell: &Path) -> &str {
    shell.file_name().and_then(OsStr::to_str).unwrap_or_default()
}

fn of_account() -> Option<PathBuf> {
    let mut text = vec![0u8; 16 << 10];
    // SAFETY: `passwd` is only numbers and pointers, so zeros are fine. All of it lives through the call, and the shell is
    // copied out of `text` before that goes.
    unsafe {
        let mut one: libc::passwd = std::mem::zeroed();
        let mut found = std::ptr::null_mut();
        let code = libc::getpwuid_r(libc::getuid(), &mut one, text.as_mut_ptr().cast(), text.len(), &mut found);
        if code != 0 || found.is_null() || one.pw_shell.is_null() {
            return None;
        }
        let shell = std::ffi::CStr::from_ptr(one.pw_shell).to_bytes().to_vec();
        Some(PathBuf::from(OsString::from_vec(shell))).filter(|s| s.is_absolute())
    }
}

/// How each shell reads the settings that a terminal gives it. All in one line are asked, and the next line only when those
/// gave nothing.
fn ways(shell: &Path) -> Vec<Vec<&'static [&'static str]>> {
    const ALL: &[&str] = &["-l", "-i", "-c"];
    const LOGIN: &[&str] = &["-l", "-c"];
    const OPEN: &[&str] = &["-i", "-c"];
    match name(shell) {
        // It reads `.bashrc` only when it isn't a login shell, and `.bash_profile` only when it is. Terminals start the first
        // on Linux, and the second on a Mac.
        "bash" if cfg!(target_os = "macos") => vec![vec![ALL, OPEN], vec![LOGIN]],
        "bash" => vec![vec![OPEN, ALL], vec![LOGIN]],
        // These take `-l` only alone.
        "csh" | "tcsh" => vec![vec![OPEN], vec![&["-c"]]],
        "sh" | "dash" | "ash" => vec![vec![LOGIN], vec![&["-c"]]],
        _ => vec![vec![ALL], vec![LOGIN]],
    }
}

/// The folders in the PATH of this shell, in its order. None: it didn't say it in time.
fn ask(shell: &Path, home: &Path, limit: Duration, env: &[(&str, &OsStr)]) -> Option<Vec<PathBuf>> {
    let until = Instant::now() + limit;
    for together in ways(shell) {
        let answers: Vec<Option<OsString>> = std::thread::scope(|s| {
            let one = |args: &'static [&'static str]| s.spawn(move || ask_once(shell, args, home, until, env));
            let all: Vec<_> = together.into_iter().map(one).collect();
            all.into_iter().map(|t| t.join().ok().flatten()).collect()
        });
        let mut folders: Vec<PathBuf> = vec![];
        for folder in answers.iter().flatten().flat_map(std::env::split_paths) {
            // One that isn't whole would be a folder of the project.
            if folder.is_absolute() {
                let folder = lasting(folder);
                if !folders.contains(&folder) {
                    folders.push(folder);
                }
            }
        }
        if !folders.is_empty() {
            return Some(folders);
        }
    }
    None
}

/// fnm makes a folder for each shell that leads to a version of Node, and those don't stay. Where it leads to does.
fn lasting(folder: PathBuf) -> PathBuf {
    let short = folder.components().any(|c| c.as_os_str() == "fnm_multishells");
    let real = short.then(|| folder.canonicalize().ok()).flatten();
    real.unwrap_or(folder)
}

fn ask_once(shell: &Path, args: &[&str], home: &Path, until: Instant, env: &[(&str, &OsStr)]) -> Option<OsString> {
    let mut c = Command::new(shell);
    c.args(args).arg(ASK).current_dir(home).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    // For settings that want to skip something slow. The others keep Oh My Zsh from asking for its update or opening tmux.
    c.env("SAVRION_ASKS_PATH", "1").env("DISABLE_AUTO_UPDATE", "true").env("ZSH_TMUX_AUTOSTART", "false");
    c.envs(env.iter().copied());
    // SAFETY: only a direct system call between fork and exec. In a session of its own it has no terminal that it could wait
    // for or read from, and everything it starts can be ended with it.
    unsafe {
        c.pre_exec(|| if libc::setsid() < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
    }
    let mut child = c.spawn().ok()?;
    let answer = child.stdout.take().and_then(|out| between_marks(out, until));
    // SAFETY: the child leads this group and isn't waited for yet, so the number is still its own.
    if let Ok(group) = i32::try_from(child.id())
        && group > 1
    {
        unsafe { libc::killpg(group, libc::SIGKILL) };
    }
    let _ = child.kill();
    let _ = child.wait();
    answer
}

/// Reads until both marks were there, and not until the end: what the settings started in the background can keep the pipe
/// open.
fn between_marks(mut out: std::process::ChildStdout, until: Instant) -> Option<OsString> {
    let find = |all: &[u8], what: &[u8]| all.windows(what.len()).position(|w| w == what);
    let (mut all, mut part) = (vec![], [0u8; 4096]);
    loop {
        let left = until.checked_duration_since(Instant::now())?;
        let mut ready = libc::pollfd { fd: out.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one descriptor that is open, for as long as the call takes.
        let n = unsafe { libc::poll(&mut ready, 1, i32::try_from(left.as_millis()).unwrap_or(i32::MAX).max(1)) };
        if n <= 0 {
            // Nothing in time, or only a signal of ours. Then the time is looked at again.
            continue;
        }
        let n = out.read(&mut part).ok().filter(|n| *n > 0)?;
        all.extend_from_slice(&part[..n]);
        match find(&all, FROM) {
            Some(at) => {
                let rest = &all[at + FROM.len()..];
                if let Some(end) = find(rest, TO) {
                    return Some(OsStr::from_bytes(&rest[..end]).to_owned());
                }
                // Longer than any PATH.
                if rest.len() > 1 << 20 {
                    return None;
                }
            }
            // Settings can print a lot. Only an unfinished mark can still count.
            None => drop(all.drain(..all.len().saturating_sub(FROM.len()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(tempfile::TempDir);

    impl Home {
        fn new() -> Home {
            Home(tempfile::tempdir().unwrap())
        }

        fn path(&self) -> PathBuf {
            self.0.path().canonicalize().unwrap()
        }

        fn put(&self, file: &str, text: &str) {
            let to = self.path().join(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
        }

        /// As from the Dock: a short PATH, and this home folder.
        fn ask(&self, shell: &str, limit: u64) -> Option<Vec<PathBuf>> {
            let home = self.path();
            let env = [
                ("HOME", home.as_os_str()),
                ("PATH", OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin")),
                ("ZDOTDIR", home.as_os_str()),
            ];
            ask(Path::new(shell), &home, Duration::from_secs(limit), &env)
        }
    }

    /// Only those that this computer has. A Mac has both; Ubuntu may lack zsh.
    fn shells(all: &[&'static str]) -> Vec<&'static str> {
        all.iter().copied().filter(|s| runs(Path::new(s))).collect()
    }

    #[test]
    fn each_file_of_zsh_and_bash_adds_its_folder() {
        for (shell, files) in
            [("/bin/zsh", &[".zshenv", ".zprofile", ".zshrc"][..]), ("/bin/bash", &[".bash_profile", ".bashrc"][..])]
        {
            if shells(&[shell]).is_empty() {
                continue;
            }
            for file in files {
                let h = Home::new();
                h.put(file, "export PATH=\"$HOME/tools of mine/bin:$PATH\"\n");
                let all = h.ask(shell, 15).unwrap();
                assert!(all.contains(&h.path().join("tools of mine/bin")), "{shell} {file}: {all:?}");
                assert!(all.contains(&PathBuf::from("/usr/bin")), "{shell} {file}: {all:?}");
            }
        }
    }

    #[test]
    fn settings_that_print_ask_fail_or_leave_something_behind() {
        for (shell, file) in [("/bin/zsh", ".zshrc"), ("/bin/bash", ".bashrc")] {
            if shells(&[shell]).is_empty() {
                continue;
            }
            for noise in [
                "echo Welcome; echo 'SAVRION-PATH'; echo '>PATH-SAVRION'\n",
                "read answer; echo \"$answer\"\n",
                "false; no-such-program-x --help; [ -z \n",
                "sleep 60 &\n",
                "yes 'a long line' | head -c 3000000\n",
                "PS1='$(sleep 60)'\n",
            ] {
                let h = Home::new();
                // The folder first: an error in the noise can end the file there.
                h.put(file, &format!("export PATH=\"$HOME/mine:$PATH\"\n{noise}"));
                let began = Instant::now();
                let all = h.ask(shell, 15).unwrap_or_else(|| panic!("{shell}: {noise}"));
                assert!(all.contains(&h.path().join("mine")), "{shell} {noise}: {all:?}");
                assert!(began.elapsed() < Duration::from_secs(12), "{shell} {noise}");
            }
        }
    }

    #[test]
    fn a_shell_that_hangs_is_ended_with_what_it_started() {
        let h = Home::new();
        let pids = h.path().join("pids");
        let text = format!("echo $$ >> '{0}'; sleep 300 & echo $! >> '{0}'; wait\n", pids.display());
        for file in [".zshenv", ".bash_profile", ".bashrc", ".profile"] {
            h.put(file, &text);
        }
        for shell in shells(&["/bin/zsh", "/bin/bash", "/bin/sh"]) {
            let _ = std::fs::remove_file(&pids);
            let began = Instant::now();
            assert_eq!(h.ask(shell, 2), None, "{shell}");
            assert!(began.elapsed() < Duration::from_secs(8), "{shell}");
            let all = std::fs::read_to_string(&pids).unwrap();
            assert!(all.lines().count() >= 2, "{shell}: {all}");
            for pid in all.lines().map(|l| l.trim().parse::<i32>().unwrap()) {
                // One that ended can wait a moment for whoever takes it over.
                let gone = || unsafe { libc::kill(pid, 0) } != 0 || is_zombie(pid);
                assert!(
                    (0..100).any(|_| gone() || (std::thread::sleep(Duration::from_millis(50)), false).1),
                    "{shell} {pid}"
                );
            }
        }
    }

    fn is_zombie(pid: i32) -> bool {
        let said = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
        let said = String::from_utf8_lossy(&said.stdout).trim().to_string();
        said.is_empty() || said.starts_with('Z')
    }

    #[test]
    fn a_folder_that_isnt_whole_never_comes_in() {
        for shell in shells(&["/bin/bash", "/bin/sh"]) {
            let h = Home::new();
            for file in [".bash_profile", ".bashrc", ".profile"] {
                h.put(file, "PATH=.:node_modules/.bin::$HOME/fine:$PATH; export PATH\n");
            }
            let all = h.ask(shell, 15).unwrap();
            assert!(all.iter().all(|f| f.is_absolute()), "{all:?}");
            assert!(all.contains(&h.path().join("fine")), "{shell}: {all:?}");
        }
    }

    #[test]
    fn the_order_of_the_shell_counts_unless_a_terminal_started_us() {
        let p = |all: &[&str]| all.iter().map(PathBuf::from).collect::<Vec<_>>();
        let (ours, shells) = (p(&["/usr/bin", "/venv/bin"]), p(&["/me/node/bin", "/usr/bin", "/bin"]));
        assert_eq!(merged(&ours, &shells, vec![], false), p(&["/me/node/bin", "/usr/bin", "/bin", "/venv/bin"]));
        assert_eq!(merged(&ours, &shells, vec![], true), p(&["/usr/bin", "/venv/bin", "/me/node/bin", "/bin"]));
        // Without an answer, what is usual comes behind ours, with one Node.
        let usual =
            p(&["/opt/homebrew/bin", "/me/.nvm/versions/node/v22.1.0/bin", "/me/.nvm/versions/node/v20.1.0/bin"]);
        assert_eq!(
            merged(&ours, &[], usual.clone(), false),
            p(&["/usr/bin", "/venv/bin", "/opt/homebrew/bin", "/me/.nvm/versions/node/v22.1.0/bin"])
        );
        let own = p(&["/me/.nvm/versions/node/v18.0.0/bin"]);
        let all = merged(&ours, &own, usual, false);
        assert_eq!(all.iter().filter(|f| f.starts_with("/me/.nvm")).count(), 1, "{all:?}");
    }

    #[test]
    fn a_project_adds_nothing() {
        let h = Home::new();
        let (project, tools) = (h.path().join("project"), h.path().join("tools"));
        for f in [&project.join("bin"), &tools] {
            std::fs::create_dir_all(f).unwrap();
        }
        let link = h.path().join("link");
        std::os::unix::fs::symlink(project.join("bin"), &link).unwrap();
        crate::keep_out(&project);
        let all = merged(&[], &[project.join("bin"), link, tools.clone()], vec![project], false);
        assert_eq!(all, [tools]);
    }

    #[test]
    fn the_usual_version_of_nvm_is_first() {
        let h = Home::new();
        for v in ["v9.11.2", "v20.10.0", "v22.3.0", "v22.12.1", "system"] {
            std::fs::create_dir_all(h.path().join(".nvm/versions/node").join(v).join("bin")).unwrap();
        }
        let names = || -> Vec<String> {
            let all = nvm_versions(&h.path().join(".nvm")).into_iter();
            all.map(|f| f.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned()).collect()
        };
        assert_eq!(names(), ["v22.12.1", "v22.3.0", "v20.10.0", "v9.11.2"]);
        h.put(".nvm/alias/default", "20\n");
        assert_eq!(names(), ["v20.10.0", "v22.12.1", "v22.3.0", "v9.11.2"]);
        h.put(".nvm/alias/default", "lts/*\n");
        assert_eq!(names()[0], "v22.12.1");
    }

    #[test]
    fn only_a_shell_that_this_computer_lists() {
        let list = "# comment\n/bin/zsh\n  /opt/homebrew/bin/fish\n#/bin/other\n";
        for (shell, is) in [
            ("/bin/zsh", true),
            ("/opt/homebrew/bin/fish", true),
            ("/bin/other", false),
            ("zsh", false),
            ("/tmp/zsh", false),
        ] {
            assert_eq!(is_listed(list, Path::new(shell)), is, "{shell}");
        }
        let mine = shell().expect("every computer has a shell");
        assert!(mine.is_absolute() && runs(&mine));
    }

    /// The whole way, with the real shell of this account. Whatever it says, everybody goes on in time.
    #[test]
    fn asking_never_keeps_anybody_long() {
        let began = Instant::now();
        begin();
        again();
        // Looking for Git while the window opens starts no shell. Whoever needs a program does, and gets the same answer.
        let l = login();
        assert!(l.waits && l.busy.is_none() && l.asked.is_none());
        drop(l);
        assert!(began.elapsed() < Duration::from_secs(1));
        settle();
        assert!(login().asked.is_some());
        assert!(began.elapsed() < PATIENCE + Duration::from_secs(2));
        let ours: Vec<PathBuf> =
            std::env::split_paths(&std::env::var_os("PATH").unwrap()).filter(|f| f.is_absolute()).collect();
        let all = folders(&ours).unwrap();
        assert!(ours.iter().all(|f| all.contains(f)), "{ours:?} in {all:?}");
    }
}
