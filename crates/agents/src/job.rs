//! Starting programs without a window, and ending them with everything they started.
//! The only file here that knows about Windows.

use std::ffi::OsStr;
use std::path::Path;
use tokio::process::{Child, Command};

/// The only place that makes a command. Without this flag a program without a console, such as our window,
/// opens a terminal on the screen for every program it starts. Their children share the hidden console.
///
/// On Linux and macOS it leads a process group of its own, with all it starts: that is its [`Job`]. It also gets the mark
/// by which the next engine knows an agent that is left after a crash (`leftovers.rs`).
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut c = command_apart(program);
    crate::leftovers::mark(&mut c);
    c
}

/// For a program that can open something of the user, such as the browser at a sign-in. It gets no [`Job`] and no mark:
/// that browser may be the one the user goes on with, so it doesn't end with Savrion, nor after a crash.
pub(crate) fn command_apart(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = make(program.as_ref());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(c.as_std_mut(), 0);
    c
}

/// For a program that makes a session of its own, such as the shell of a terminal: `setsid` refuses a program that
/// already leads a group. No mark for the next engine either: what the user starts there is theirs, and a program that
/// outlives its terminal, such as tmux, was meant to.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn command_for_session(program: impl AsRef<OsStr>) -> Command {
    make(program.as_ref())
}

fn make(program: &OsStr) -> Command {
    let mut c = Command::new(program);
    computer::equip(c.as_std_mut());
    #[cfg(windows)]
    c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    c.kill_on_drop(true);
    c
}

/// It gets what other programs leave of the processor, and so does everything it starts.
pub fn after_others(c: &mut Command) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW,
        };
        c.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    #[cfg(not(windows))]
    let _ = c;
}

/// A line the user wrote, run by the shell of the system as it is written: `cmd /d /s /c "line"` on Windows, with
/// cmd.exe from the system folder and not from wherever the current folder is.
pub fn shell(line: &str) -> Command {
    // It looks for programs itself, also for one that was installed a minute ago.
    computer::refresh();
    #[cfg(windows)]
    {
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let mut c = command(Path::new(&system).join(r"System32\cmd.exe"));
        // `/s` takes the outer quotes away and leaves the line as it is. `/d`: no AutoRun of the user's cmd.
        c.raw_arg(format!("/d /s /c \"{line}\""));
        // Otherwise cmd looks for `npm` in the copy first, where the agent could put one of its own.
        c.env("NoDefaultCurrentDirectoryInExePath", "1");
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = command("sh");
        c.arg("-c").arg(line);
        c
    }
}

/// Git settings that start a program. The agents run git in the copy by themselves, also when they start, and the
/// settings file of the copy can be changed with one yes, like any file there. These settings switch all of them off,
/// for the agent and for every program it starts: they go in its environment, and git reads that last.
///
/// `real`: a trusted project in the user's own folder. A commit or push should work there as in their own terminal, with
/// their hooks, keys and sign-in. Only what Git would start by itself, at any look at the folder, stays off: also the
/// filters and diff programs that came with the repository. See `planted`.
pub async fn git_guard(top: &Path, real: bool) -> Vec<(String, String)> {
    if real {
        let off = [("core.fsmonitor", "false"), ("core.pager", "cat")];
        let mut off: Vec<(String, String)> = off.map(|(k, v)| (k.into(), v.into())).into();
        // With it, `git log` starts `gpg.program`.
        off.push(("log.showSignature".into(), "false".into()));
        // `git diff` saves the list of files again when only a time changed. See `GIT_OPTIONAL_LOCKS` below.
        off.push(("diff.autoRefreshIndex".into(), "false".into()));
        let drivers =
            r"^(filter\..*\.(clean|smudge|process)|diff\..*\.(command|textconv)|diff\.external)$";
        if let Some(said) = named(top, drivers).await {
            off.extend(planted(&said));
        }
        let mut all = settings(off);
        // Otherwise a plain `git status` saves the list of files again, and that starts the hook `post-index-change`.
        all.push(("GIT_OPTIONAL_LOCKS".into(), "0".into()));
        return all;
    }
    let Some(said) = named(top, computer::GIT_PROGRAMS).await else {
        return refuse();
    };
    if cannot_be_off(&said) {
        return refuse();
    }
    let mut off = planted(&said);
    // These apply even when there were no local settings at startup.
    let fixed = [
        ("core.fsmonitor", "false"),
        ("core.hooksPath", "/dev/null"),
        ("core.sshCommand", "ssh"),
        ("core.askPass", "false"),
        ("core.editor", "false"),
        ("sequence.editor", "false"),
        ("core.pager", "cat"),
        ("credential.helper", ""),
        ("gpg.program", "gpg"),
        ("gpg.openpgp.program", "gpg"),
        ("gpg.x509.program", "gpgsm"),
        ("gpg.ssh.program", "ssh-keygen"),
        ("gpg.ssh.defaultKeyCommand", ""),
        ("log.showSignature", "false"),
        ("commit.gpgSign", "false"),
        ("tag.gpgSign", "false"),
        ("protocol.ext.allow", "never"),
    ];
    off.extend(fixed.map(|(k, v)| (k.into(), v.into())));
    let proxy = off.iter().any(|(key, _)| key == "core.gitproxy");
    let mut env = settings(off);
    if proxy {
        // The first matching core.gitProxy wins, even before a command-line override.
        env.push(("GIT_PROXY_COMMAND".into(), "false".into()));
    }
    env
}

/// For when the settings of a folder can't be left out. Git says no then, and other commands in the terminal still work.
fn refuse() -> Vec<(String, String)> {
    vec![("GIT_CONFIG_COUNT".into(), "unreadable".into())]
}

/// If the folder has a setting that can't be left out. An empty one is fine.
fn cannot_be_off(said: &str) -> bool {
    let mut parts = said.split('\0');
    while let (Some(scope), Some(line)) = (parts.next(), parts.next()) {
        let value = line.strip_prefix("gc.recentobjectshook");
        if ["local", "worktree"].contains(&scope) && value.is_some_and(|v| v != "\n") {
            return true;
        }
    }
    false
}

/// What [`planted`] finds in this folder. Reading settings runs nothing.
async fn named(top: &Path, drivers: &str) -> Option<String> {
    let ask = command(computer::git()?)
        .args([
            "config",
            "--show-scope",
            "--includes",
            "-z",
            "--get-regexp",
            drivers,
        ])
        .current_dir(top)
        .stdin(std::process::Stdio::null())
        .output();
    match tokio::time::timeout(std::time::Duration::from_secs(5), ask).await {
        Ok(Ok(out)) if out.status.success() => String::from_utf8(out.stdout).ok(),
        // No matches, including an ordinary folder without a repository.
        Ok(Ok(out)) if out.status.code() == Some(1) && out.stderr.is_empty() => Some(String::new()),
        _ => None,
    }
}

/// What takes the place of a diff program: the diff of Git itself. Git stops with an error when it's empty.
const OWN_DIFF: &str =
    r#"f() { git --no-pager diff --no-index --no-ext-diff --no-textconv -- "$2" "$5"; :; }; f"#;

/// Of `git config --show-scope -z`: the programs that only the settings of this repository name, each with what takes its
/// place. One that the user's own settings name (such as Git LFS) gets that value, so it stays when the repository says
/// the same. `crates/git/src/planted.rs` does the same for our own Git.
///
/// `filter.*.required` stays as the repository has it. With it, Git refuses to add a file that should have gone through
/// the filter. Without it, Git would store that file unfiltered, and saying it here would break `git status`.
fn planted(said: &str) -> Vec<(String, String)> {
    let mut all: std::collections::BTreeMap<&str, (Option<&str>, Option<&str>)> =
        Default::default();
    let mut parts = said.split('\0');
    while let (Some(scope), Some(line)) = (parts.next(), parts.next()) {
        let (key, value) = line.split_once('\n').unwrap_or((line, ""));
        let (user, here) = all.entry(key).or_default();
        // The last one counts, and those of the repository come last.
        *(if ["local", "worktree"].contains(&scope) {
            here
        } else {
            user
        }) = Some(value);
    }
    let mut off = std::collections::BTreeMap::new();
    for (key, (user, here)) in all {
        if here.is_none() {
            continue;
        }
        let section = key.split('.').next().unwrap_or_default();
        let (prefix, name) = key.rsplit_once('.').unwrap_or(("", key));
        let instead = match section {
            "diff" | "filter" | "merge" => {
                if user == here {
                    continue;
                }
                user.unwrap_or(match name {
                    "textconv" => "cat",
                    "command" | "external" => OWN_DIFF,
                    "driver" => "false",
                    _ => "",
                })
            }
            "hook" => {
                off.insert(format!("{prefix}.enabled"), "false".into());
                continue;
            }
            // The fixed overrides already reset all helpers, including scoped ones.
            // Do not put credential URLs or helper arguments into the agent's environment.
            "credential" | "gpg" | "sequence" => continue,
            "core" if !matches!(name, "gitproxy" | "alternaterefscommand") => continue,
            "alias" => "!exit 1",
            "submodule" => "none",
            // `ext` is always off, see `git_guard`. For the others the general value has to stay.
            "protocol" => continue,
            // See `cannot_be_off`.
            "gc" => continue,
            // The name of a computer can stay.
            "sendemail"
                if name == "smtpserver" && !computer::is_mail_program(here.unwrap_or_default()) =>
            {
                continue;
            }
            // It gets the changes, and Git shows what comes out.
            "interactive" => "cat",
            "remote" if name == "uploadpack" => "git-upload-pack",
            "remote" if name == "receivepack" => "git-receive-pack",
            _ => "false",
        };
        off.insert(key.to_string(), instead.to_string());
    }
    off.into_iter().collect()
}

fn settings(off: Vec<(String, String)>) -> Vec<(String, String)> {
    // In place of any that the user's environment has: Codex leaves names with KEY out for its commands, so a
    // count that includes those would make git fail.
    let mut env = vec![("GIT_CONFIG_COUNT".to_string(), off.len().to_string())];
    for (i, (key, value)) in off.into_iter().enumerate() {
        env.push((format!("GIT_CONFIG_KEY_{i}"), key));
        env.push((format!("GIT_CONFIG_VALUE_{i}"), value));
    }
    env
}

#[cfg(windows)]
pub use windows::{Job, is_ours, running};

#[cfg(windows)]
mod windows {
    use super::Child;
    use std::io::{Error, Result};
    use std::mem::{ManuallyDrop, size_of, size_of_val, zeroed};
    use std::path::{Path, PathBuf};
    use std::ptr::{addr_of, addr_of_mut, null, null_mut};
    use std::sync::{Arc, Mutex, Weak};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::*;
    use windows_sys::Win32::System::Threading::*;

    /// A program and everything it started. Windows ends all of it when this is dropped, also when we crash.
    /// What goes on after a turn is in it too, and isn't ended by [`Job::end`] and [`Job::end_others`].
    pub struct Job(HANDLE, Mutex<Vec<Weak<crate::kept::Kept>>>);

    // SAFETY: a job handle may be used from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    /// The programs that run in a job with one of these in it, each only while its `Job` lives.
    static KNOWN: Mutex<Vec<(PathBuf, usize)>> = Mutex::new(vec![]);

    /// The ids of everything that runs for a folder, such as the copy of a task: its agent, its checks and its
    /// terminals, with all they started.
    pub fn running(top: &Path) -> Vec<u32> {
        // Held all along, so that no handle is closed while it's asked.
        let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids: Vec<u32> = vec![];
        for (_, job) in known.iter().filter(|(t, _)| t == top) {
            // Only borrowed: dropping it here would end everything in it.
            ids.extend(ManuallyDrop::new(Job(*job as HANDLE, Mutex::default())).programs());
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// If this program was started by an agent, a check or a terminal, or by something they started. Also when the one that
    /// started it is gone: a program never leaves its job.
    pub fn is_ours(program: u32) -> bool {
        let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the handles in `KNOWN` are open as long as they're in it. The other one is closed here.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, program);
            if process.is_null() {
                return false;
            }
            let found = known.iter().any(|(_, job)| {
                let mut there = 0;
                IsProcessInJob(process, *job as HANDLE, &mut there) != 0 && there != 0
            });
            CloseHandle(process);
            found
        }
    }

    impl Job {
        pub fn new(child: &Child) -> Result<Job> {
            let process = child
                .raw_handle()
                .ok_or_else(|| Error::other("it ended right away"))?;
            Job::of(process.cast())
        }

        /// For a program that was started another way, such as the shell of a terminal.
        pub fn of(process: HANDLE) -> Result<Job> {
            let job = Job::empty()?;
            // SAFETY: a plain call with two open handles.
            match unsafe { AssignProcessToJobObject(job.0, process) } {
                0 => Err(Error::last_os_error()),
                _ => Ok(job),
            }
        }

        /// Nothing runs in it yet.
        pub fn empty() -> Result<Job> {
            // SAFETY: plain calls with values that live long enough. `Job` closes the handle.
            unsafe {
                let job = CreateJobObjectW(null(), null());
                if job.is_null() {
                    return Err(Error::last_os_error());
                }
                let job = Job(job, Mutex::default());
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let (data, size) = (addr_of!(limits).cast(), size_of_val(&limits) as u32);
                if SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, data, size)
                    == 0
                {
                    return Err(Error::last_os_error());
                }
                Ok(job)
            }
        }

        /// From now on this program and what it starts is in here too. It stays in the job where it was.
        pub fn add(&self, program: u32) -> Result<()> {
            // SAFETY: the handle is closed here.
            unsafe {
                let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, program);
                if process.is_null() {
                    return Err(Error::last_os_error());
                }
                let done = match AssignProcessToJobObject(self.0, process) {
                    0 => Err(Error::last_os_error()),
                    _ => Ok(()),
                };
                CloseHandle(process);
                done
            }
        }

        /// This goes on when the rest ends.
        pub fn spare(&self, kept: &Arc<crate::kept::Kept>) {
            let mut all = self.1.lock().unwrap_or_else(|e| e.into_inner());
            all.retain(|k| k.strong_count() > 0);
            all.push(Arc::downgrade(kept));
        }

        /// The programs that go on when the rest ends.
        pub fn spared(&self) -> Vec<u32> {
            // First out of the lock: letting go of the last one closes its job.
            let all: Vec<_> = {
                let all = self.1.lock().unwrap_or_else(|e| e.into_inner());
                all.iter().filter_map(Weak::upgrade).collect()
            };
            all.iter().flat_map(|k| k.programs()).collect()
        }

        /// Says for which folder it runs, for `running`.
        pub fn runs_for(self, top: &Path) -> Job {
            let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
            known.push((top.to_owned(), self.0 as usize));
            drop(known);
            self
        }

        /// The ids of all programs that run in it. Nothing if Windows doesn't tell.
        pub fn programs(&self) -> Vec<u32> {
            const MAX: usize = 4096;
            #[repr(C)]
            struct List {
                assigned: u32,
                listed: u32,
                ids: [usize; MAX],
            }
            // SAFETY: `List` has the layout of JOBOBJECT_BASIC_PROCESS_ID_LIST, with more room.
            unsafe {
                let mut list: Box<List> = Box::new(zeroed());
                let data = addr_of_mut!(*list).cast();
                QueryInformationJobObject(
                    self.0,
                    JobObjectBasicProcessIdList,
                    data,
                    size_of::<List>() as u32,
                    null_mut(),
                );
                list.ids[..(list.listed as usize).min(MAX)]
                    .iter()
                    .map(|id| *id as u32)
                    .collect()
            }
        }

        /// Ends all programs in it except these, and waits up to half a second until they're really gone: Windows
        /// ends a program only after TerminateProcess returns, and files must be still when this returns.
        pub fn end_others(&self, keep: &[u32]) {
            let spared = self.spared();
            let ends = |id: &u32| !keep.contains(id) && !spared.contains(id);
            self.end_these(&self.programs().into_iter().filter(ends).collect::<Vec<_>>());
        }

        /// The same for these, as far as they are in it.
        pub fn end_these(&self, ids: &[u32]) {
            let mut ended = vec![];
            for id in ids.iter().copied() {
                // SAFETY: the handle is closed below. Checking the job again makes sure that Windows
                // hasn't given this id to a program of somebody else in the meantime.
                unsafe {
                    let access =
                        PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
                    let process = OpenProcess(access, 0, id);
                    if process.is_null() {
                        continue;
                    }
                    let mut ours = 0;
                    let ok = IsProcessInJob(process, self.0, &mut ours) != 0 && ours != 0;
                    // It fails for a program that is ending already. That one was waited for before.
                    if ok && TerminateProcess(process, 1) != 0 {
                        ended.push(process);
                    } else {
                        CloseHandle(process);
                    }
                }
            }
            let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
            for process in ended {
                let left = until.saturating_duration_since(std::time::Instant::now());
                // SAFETY: our own handles, closed once.
                unsafe {
                    WaitForSingleObject(process, left.as_millis() as u32);
                    CloseHandle(process);
                }
            }
        }

        /// Ends everything in it, except what goes on.
        pub fn end(&self) {
            // One of them can just be starting another.
            for _ in 0..5 {
                let spared = self.spared();
                if spared.is_empty() {
                    // SAFETY: our own handle.
                    unsafe { TerminateJobObject(self.0, 1) };
                    return;
                }
                let left: Vec<u32> = self
                    .programs()
                    .into_iter()
                    .filter(|id| !spared.contains(id))
                    .collect();
                if left.is_empty() {
                    return;
                }
                self.end_these(&left);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
            known.retain(|(_, job)| *job != self.0 as usize);
            // SAFETY: our own handle, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "job_unix.rs"]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use unix::{Job, end_all, is_ours, running};

/// Compiles elsewhere, but doesn't keep the promise yet that Stop ends every program.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub struct Job;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn running(_: &Path) -> Vec<u32> {
    vec![]
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn is_ours(_: u32) -> bool {
    false
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn end_all() {}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
impl Job {
    pub fn empty() -> std::io::Result<Job> {
        Ok(Job)
    }
    pub fn add(&self, _: u32) -> std::io::Result<()> {
        Ok(())
    }
    pub fn spare(&self, _: &std::sync::Arc<crate::kept::Kept>) {}
    pub fn spared(&self) -> Vec<u32> {
        vec![]
    }
    pub fn end_these(&self, _: &[u32]) {}
    pub fn new(_: &Child) -> std::io::Result<Job> {
        Ok(Job)
    }
    pub fn runs_for(self, _: &Path) -> Job {
        self
    }
    pub fn programs(&self) -> Vec<u32> {
        vec![]
    }
    pub fn end_others(&self, _: &[u32]) {}
    pub fn end(&self) {}
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[tokio::test]
    async fn strict_git_guards_a_project_and_fails_closed_when_settings_break() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let git = async |args: &[&str], guard: &[(String, String)]| {
            super::command(computer::git().unwrap())
                .args(args)
                .current_dir(top)
                .env("GIT_CONFIG_GLOBAL", top.join("none"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .envs(guard.iter().cloned())
                .output()
                .await
                .unwrap()
        };
        let plain = super::git_guard(top, false).await;
        assert!(git(&["init", "-q"], &plain).await.status.success());
        let config = top.join(".git/config");
        let mut contents = std::fs::read_to_string(&config).unwrap();
        contents.push_str(
            "[alias]\nlocal-test = !echo ran > marker\n\
             [core]\ngitProxy = local-proxy\nsshCommand = local-ssh\neditor = local-editor\n\
             [credential \"https://example.invalid\"]\nhelper = local-helper\n\
             [hook \"local\"]\nevent = pre-commit\ncommand = local-hook\n\
             [merge \"mine\"]\ndriver = local-merge\n\
             [gpg \"ssh\"]\nprogram = local-keygen\n\
             [lfs \"customtransfer.mine\"]\npath = local-transfer\n",
        );
        std::fs::write(&config, &contents).unwrap();
        let guard = super::git_guard(top, false).await;
        assert!(!git(&["local-test"], &guard).await.status.success());
        assert!(!top.join("marker").exists());
        assert!(
            guard
                .iter()
                .any(|(k, v)| k == "GIT_PROXY_COMMAND" && v == "false")
        );
        assert!(guard.iter().all(|(_, v)| !v.contains("local-helper")));
        for (key, expected) in [
            ("core.hooksPath", "/dev/null"),
            ("core.sshCommand", "ssh"),
            ("core.editor", "false"),
            ("credential.helper", ""),
            ("hook.local.enabled", "false"),
            ("merge.mine.driver", "false"),
            ("gpg.ssh.program", "ssh-keygen"),
            ("lfs.customtransfer.mine.path", "false"),
        ] {
            let out = git(&["config", "--get", key], &guard).await;
            assert!(out.status.success(), "{key}");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                expected,
                "{key}"
            );
        }
        std::fs::write(&config, "[broken\n").unwrap();
        let failed = super::git_guard(top, false).await;
        std::fs::write(&config, contents).unwrap();
        // Even a repaired file must not run a command that the scan never saw.
        assert!(!git(&["local-test"], &failed).await.status.success());
        assert!(!top.join("marker").exists());
        let trusted = super::git_guard(top, true).await;
        assert!(git(&["local-test"], &trusted).await.status.success());
        assert!(top.join("marker").exists());
    }

    /// The user's own folder, with programs in the settings of the repository, as they come along in a folder of someone else.
    #[tokio::test]
    async fn a_repository_starts_no_programs_of_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().join("r");
        std::fs::create_dir(&top).unwrap();
        let global = tmp.path().join("global");
        let theirs = "[user]\nname = a\nemail = a@b.invalid\n[core]\nautocrlf = false\n";
        std::fs::write(&global, theirs).unwrap();
        let ran = tmp.path().join("ran").to_string_lossy().replace('\\', "/");
        let git = async |args: &str, guard: &[(String, String)]| {
            let mut c = super::command(computer::git().unwrap());
            c.current_dir(&top)
                .args(args.split(' '))
                .envs(guard.iter().cloned());
            c.env("GIT_CONFIG_GLOBAL", &global)
                .env("GIT_CONFIG_NOSYSTEM", "1");
            let out = c.output().await.unwrap();
            let said = [out.stdout, out.stderr].concat();
            (
                out.status.success(),
                String::from_utf8_lossy(&said).into_owned(),
            )
        };
        let write = |name: &str, text: &str| std::fs::write(top.join(name), text).unwrap();
        git("init -q", &[]).await;
        for name in ["plain", "kept", "same", "a.text", "z.out"] {
            write(name, "one\n");
            // Not in the same moment as the list of Git, or it reads them all again.
            let file = std::fs::File::options()
                .write(true)
                .open(top.join(name))
                .unwrap();
            file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60))
                .unwrap();
        }
        git("add -A", &[]).await;
        git("commit -qm one", &[]).await;

        let run = |what: &str| format!("\"echo {what} >> '{ran}'; cat\"");
        let here = format!(
            "[filter \"plain\"]\nclean = {0}\n[include]\npath = more\n\
             [extensions]\nworktreeConfig = true\n",
            run("clean")
        );
        let config = std::fs::read_to_string(top.join(".git/config")).unwrap();
        write(".git/config", &(config + &here));
        write(
            ".git/more",
            &format!(
                "[filter \"kept\"]\nprocess = {}\nrequired = true\n",
                run("process")
            ),
        );
        let diffs = format!(
            "[diff \"t\"]\ntextconv = {}\n[diff \"c\"]\ncommand = {}\n",
            run("text"),
            run("diff")
        );
        write(".git/config.worktree", &diffs);
        write(
            ".git/info/attributes",
            "plain filter=plain\nkept filter=kept\n*.text diff=t\n*.out diff=c\n",
        );

        // A hook, and a signature that `git log` would check with a program of the repository.
        std::fs::create_dir_all(top.join(".git/hooks")).unwrap();
        write(
            ".git/hooks/post-index-change",
            &format!("#!/bin/sh\necho hook >> '{ran}'\n"),
        );
        write("gpg.sh", &format!("#!/bin/sh\necho gpg >> '{ran}'\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for name in [".git/hooks/post-index-change", "gpg.sh"] {
                std::fs::set_permissions(top.join(name), std::fs::Permissions::from_mode(0o700))
                    .unwrap();
            }
        }
        let gpg = top.join("gpg.sh").to_string_lossy().replace('\\', "/");
        git("config log.showSignature true", &[]).await;
        git(&format!("config gpg.program {gpg}"), &[]).await;
        let (_, commit) = git("cat-file commit HEAD", &[]).await;
        let signed =
            "gpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\n";
        write(
            "signed",
            &commit.replacen("\n\n", &format!("\n{signed}"), 1),
        );
        let (_, id) = git("hash-object -t commit -w signed", &[]).await;
        assert!(git(&format!("update-ref HEAD {}", id.trim()), &[]).await.0);

        let guard = super::git_guard(&top, true).await;
        let keys: Vec<&str> = guard
            .iter()
            .filter(|(k, _)| k.contains("_KEY_"))
            .map(|(_, v)| v.as_str())
            .collect();
        for key in [
            "filter.plain.clean",
            "filter.kept.process",
            "diff.t.textconv",
            "diff.c.command",
        ] {
            assert!(keys.contains(&key), "{key} isn't in {keys:?}");
        }
        assert!(!keys.contains(&"filter.kept.required"), "{keys:?}");
        for name in ["plain", "a.text", "z.out"] {
            write(name, "other\n");
        }
        // The same text at another time: Git then wants to save its list again.
        let touch = |ago: u64| {
            let file = std::fs::File::options()
                .write(true)
                .open(top.join("same"))
                .unwrap();
            file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(ago))
                .unwrap();
        };
        touch(600);
        let (ok, said) = git("status --short", &guard).await;
        assert!(ok && said.contains("plain"), "{said}");
        assert!(git("--no-pager log -1", &guard).await.0);
        let (ok, said) = git("--no-pager diff", &guard).await;
        assert!(ok && said.matches("+other").count() == 3, "{said}");
        // Looking at the folder started nothing. What follows is an action, and there hooks run as in a terminal.
        assert!(
            !Path::new(&ran).exists(),
            "{}",
            std::fs::read_to_string(&ran).unwrap()
        );
        // A filter that has to run, and didn't: Git refuses that file instead of storing it as it is.
        write("kept", "a secret\n");
        assert!(!git("add kept", &guard).await.0);
        assert_eq!(git("show :kept", &guard).await.1, "one\n");
        let before = std::fs::read_to_string(&ran).unwrap_or_default();
        assert!(before.lines().all(|l| l == "hook"), "{before}");
        std::fs::write(&ran, "").unwrap();

        // In a copy too `git diff` shows what changed and starts none of them, also when there is one for every file.
        for lines in [3, 4] {
            if lines == 4 {
                write(
                    ".git/more",
                    &format!("[diff]\nexternal = {}\n", run("external")),
                );
                write("same", "other\n");
            }
            let guard = super::git_guard(&top, false).await;
            let (ok, said) = git("--no-pager diff -- plain a.text z.out same", &guard).await;
            assert!(ok && said.matches("+other").count() == lines, "{said}");
            assert!(git("--no-pager diff --stat -- plain same", &guard).await.0);
        }
        assert_eq!(std::fs::read_to_string(&ran).unwrap(), "");
        write(".git/more", "");
        write("same", "one\n");
        // And without the guard they do run.
        git("--no-pager diff -- plain a.text z.out", &[]).await;
        git("--no-pager log -1", &[]).await;
        touch(300);
        git("status", &[]).await;
        let ran = std::fs::read_to_string(&ran).unwrap();
        assert!(
            ["clean", "text", "diff", "gpg", "hook"]
                .iter()
                .all(|what| ran.contains(what)),
            "{ran}"
        );

        // What the user's own settings say stays, also when the repository repeats it.
        let said = |here: &str| {
            format!(
                "global\0filter.lfs.clean\ngit-lfs clean -- %f\0local\0filter.lfs.clean\n{here}\0"
            )
        };
        assert_eq!(super::planted(&said("git-lfs clean -- %f")), []);
        let back = (
            "filter.lfs.clean".to_string(),
            "git-lfs clean -- %f".to_string(),
        );
        assert_eq!(super::planted(&said("evil")), [back]);
    }

    #[tokio::test]
    async fn a_folders_own_settings_are_left_out() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let git = async |line: &str, guard: &[(String, String)]| {
            let out = super::command(computer::git().unwrap())
                .args(line.split(' '))
                .current_dir(top)
                .env("GIT_CONFIG_GLOBAL", top.join("none"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .envs(guard.iter().cloned())
                .output()
                .await
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
            (out.status.success(), said)
        };
        assert!(git("init -q", &[]).await.0);
        std::fs::write(top.join("run.sh"), "echo x >> ran\n").unwrap();
        assert!(git("add run.sh", &[]).await.0);
        let config = top.join(".git/config");
        let before = std::fs::read_to_string(&config).unwrap()
            + "[user]\nname = a\nemail = a@example.invalid\n";
        let more = "[trailer \"x\"]\ncmd = sh run.sh\n[trailer \"y\"]\ncommand = sh run.sh\n\
             [tar \"x\"]\ncommand = sh run.sh\n[interactive]\ndiffFilter = sh run.sh\n\
             [protocol]\nallow = always\n[remote \"x\"]\nurl = ext::sh run.sh\n\
             [sendemail]\nsmtpServer = mail.example.com\ntoCmd = sh run.sh\n\
             [sendemail \"x\"]\nsmtpServer = /x\n[imap]\ntunnel = sh run.sh\n";
        std::fs::write(&config, before.clone() + more).unwrap();
        let guard = super::git_guard(top, false).await;
        for (key, value) in [
            ("trailer.x.cmd", "false"),
            ("trailer.y.command", "false"),
            ("tar.x.command", "false"),
            ("interactive.diffFilter", "cat"),
            ("protocol.allow", "always"),
            ("protocol.ext.allow", "never"),
            ("sendemail.smtpServer", "mail.example.com"),
            ("sendemail.x.smtpServer", "false"),
            ("sendemail.toCmd", "false"),
            ("imap.tunnel", "false"),
        ] {
            let said = git(&format!("config --get {key}"), &guard).await;
            assert_eq!(said, (true, value.to_string()), "{key}");
        }
        for line in [
            "commit -q --allow-empty -m m --trailer x=1",
            "commit -q --allow-empty -m m --trailer y=1",
            "archive --format=x HEAD",
            "fetch x",
        ] {
            git(line, &guard).await;
            assert!(!top.join("ran").exists(), "{line}");
            git(line, &[]).await;
            assert!(top.join("ran").exists(), "{line}, with its own settings");
            std::fs::remove_file(top.join("ran")).unwrap();
        }

        // An empty one is fine. With another one Git says no.
        let hook = before + "[gc]\nrecentObjectsHook =\n";
        std::fs::write(&config, &hook).unwrap();
        let guard = super::git_guard(top, false).await;
        assert!(git("gc -q", &guard).await.0);
        std::fs::write(
            &config,
            hook.replace("Hook =", "Hook = sh run.sh\nrecentObjectsHook ="),
        )
        .unwrap();
        let guard = super::git_guard(top, false).await;
        assert_eq!(guard, super::refuse());
        assert!(!git("gc", &guard).await.0);
        assert!(!top.join("ran").exists());
    }

    /// Once hundreds of terminals opened on the screen, because one place forgot the flag.
    #[test]
    fn commands_are_only_made_here() {
        let mut found = vec![];
        let top = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut folders = vec![top.join("src"), top.join("tests"), top.join("examples")];
        while let Some(folder) = folders.pop() {
            for file in std::fs::read_dir(folder).unwrap() {
                let path = file.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                // Written in two parts, so that this line isn't found.
                let many = text.matches(concat!("Command:", ":new")).count();
                found.extend((many > 0).then(|| (path.file_name().unwrap().to_owned(), many)));
            }
        }
        assert_eq!(found, [("job.rs".into(), 1)]);
    }
}
