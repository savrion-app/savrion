//! New projects: a repository from somewhere else, or a new empty folder. Both with the user's own Git and its own
//! sign-in. Savrion keeps no passwords and asks for none.

use crate::address::Address;
use crate::run::{Out, patience};
use crate::{Git, delete, other, plain_path, problem, text_file};
use protocol::{Problem, ProblemKind};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// Where a clone comes from.
#[derive(Debug, PartialEq)]
pub struct Source {
    pub url: String,
    /// Of the new folder.
    pub name: String,
    /// A folder on this computer that the user typed. Only then Git may read local files.
    pub here: bool,
}

/// Where Git can get a repository from: `https://`, `ssh://`, `git://`, `git@host:path`, `owner/name` on GitHub, or a
/// folder on this computer (also as `file://`).
pub fn source(said: &str) -> Result<Source, Problem> {
    let said = said.trim();
    let no = || {
        problem(
            ProblemKind::Other,
            "This isn't an address of a repository. Use one like https://github.com/owner/name or owner/name.",
            None,
        )
    };
    let odd = |c: char| c.is_control() || c.is_whitespace();
    // `-` would be read as a switch of Git or of ssh, also as the host after `@`, `/` or `:`. `ext::` and `fd::` (any
    // `::`) name a helper program instead of a place.
    let switch = ["@-", "/-", ":-", "\\-"].iter().any(|p| said.contains(p));
    let lower = said.to_ascii_lowercase();
    let helper = said.contains("::") || ["ext:", "fd:"].iter().any(|p| lower.starts_with(p));
    if said.is_empty() || said.starts_with('-') || switch || helper || said.chars().any(odd) {
        return Err(no());
    }
    let simple = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let (url, here) = match said.split_once('/') {
        Some((owner, name)) if simple(owner) && simple(name) && !said.contains(':') => {
            (format!("https://github.com/{owner}/{name}"), false)
        }
        _ => {
            let web = ["https://", "ssh://", "git://"].iter().any(|p| lower.starts_with(p));
            let scp = said.split_once(':').is_some_and(|(host, _)| host.contains('@') && !host.contains('/'));
            let here = lower.starts_with("file://") || Path::new(said).is_absolute();
            if !(web || scp || here) || (scp && said.contains(['?', '#'])) {
                return Err(no());
            }
            if let Some((scheme, rest)) = lower.split_once("://") {
                // Query strings and fragments can hold keys. Only HTTPS sign-ins can be passed privately.
                let host = rest.split('/').next().unwrap_or_default();
                if rest.contains(['?', '#']) || (web && (host.is_empty() || rest.contains('\\'))) {
                    return Err(no());
                }
                if let Some((who, host)) = host.rsplit_once('@')
                    && (host.is_empty() || !(scheme == "https" || (scheme == "ssh" && simple(who))))
                {
                    return Err(no());
                }
            }
            (said.to_string(), here)
        }
    };
    let last = url.trim_end_matches(['/', '\\']).rsplit(['/', '\\', ':']).next().unwrap_or_default();
    let name = last.strip_suffix(".git").unwrap_or(last);
    if !simple(name) || name.trim_matches('.').is_empty() {
        return Err(no());
    }
    let name = name.to_string();
    Ok(Source { url, name, here })
}

/// What Git says it does while it clones, such as "Receiving objects", and how far, when it says that.
pub fn progress(line: &str) -> Option<(String, Option<u8>)> {
    let line = line.trim().strip_prefix("remote: ").unwrap_or(line.trim());
    let (phase, rest) = line.split_once(':')?;
    let known = ["Counting objects", "Compressing objects", "Receiving objects", "Resolving deltas", "Updating files"];
    if !known.contains(&phase) {
        return None;
    }
    let percent = rest.trim().split('%').next().and_then(|n| n.trim().parse::<u8>().ok());
    Some((phase.to_string(), percent.filter(|p| *p <= 100)))
}

/// In `.git` of a clone that is whole: from where it came, without a name or a password.
const DONE: &str = "savrion-done";
/// How long a scanner may look at the files of a new clone. They are all new, so it looks at each of them.
const SCAN: Duration = Duration::from_secs(10);

// Earlier versions could leave a sign-in in the remote. Don't finish those clones automatically.
fn receipt(url: &str) -> String {
    format!("clean\n{}", crate::push::place(url))
}

/// A clone of this address that only has to get its name. Not one from long ago: there can be newer commits.
fn finished(half: &Path, url: &str) -> bool {
    let file = half.join(".git").join(DONE);
    let young = || fs::metadata(&file).ok()?.modified().ok()?.elapsed().ok().map(|e| e < Duration::from_secs(3600));
    fs::read_to_string(&file).is_ok_and(|from| from == receipt(url)) && young() == Some(true)
}

/// The last step of a clone. Windows doesn't rename a folder while another program has one file in it open. What was
/// fetched is never thrown away because of that.
fn name_it(
    half: &Path,
    folder: &Path,
    stop: &AtomicBool,
    heard: &mut impl FnMut(String, Option<u8>),
) -> Result<PathBuf, Problem> {
    let began = Instant::now();
    loop {
        match computer::rename_for(half, folder, Duration::from_millis(500)) {
            Ok(()) => {
                let _ = fs::remove_file(folder.join(".git").join(DONE));
                return Ok(folder.into());
            }
            Err(_) if stop.load(std::sync::atomic::Ordering::Relaxed) => {
                let _ = delete(half);
                return Err(problem(ProblemKind::Other, "The clone was stopped. Nothing was kept.", None));
            }
            Err(_) if began.elapsed() < SCAN => {
                heard("Waiting for another program that reads the new files".into(), None)
            }
            Err(e) => {
                let text = "All files are here, but another program still has them open, maybe a virus scanner. Clone it \
                            again in a minute: then it's there at once.";
                return Err(problem(ProblemKind::FolderBusy, text, Some(format!("{}: {e}", half.display()))));
            }
        }
    }
}

impl Git {
    /// Clones into `<into>/<name>`, which must not be there yet. It goes into a hidden folder next to it first, so a
    /// clone that fails or is stopped leaves nothing behind. `heard` gets Git's progress.
    pub fn clone_into(
        &self,
        said: &str,
        into: &Path,
        stop: &AtomicBool,
        mut heard: impl FnMut(String, Option<u8>),
    ) -> Result<PathBuf, Problem> {
        let Source { url, name, here } = source(said)?;
        let into = plain_path(into)?;
        if !into.is_dir() {
            return Err(other("This folder doesn't exist.", into.display()));
        }
        let folder = into.join(&name);
        if fs::symlink_metadata(&folder).is_ok() {
            let text = "A folder with this name is already there. Choose another place.";
            return Err(problem(ProblemKind::Other, text, Some(folder.display().to_string())));
        }
        let half = into.join(format!(".{name}.savrion-clone"));
        // All of it came the last time, and only its name was still to do.
        if finished(&half, &url) {
            return name_it(&half, &folder, stop, &mut heard);
        }
        // The user's own settings only to reach the place: sign-in, ssh, proxy. Only the protocols named here, so also a
        // rewrite in the settings (`insteadOf`) can't lead to a helper program or to local files the user didn't name.
        // Hooks and fsmonitor are off for every `git` we start, and submodules aren't cloned.
        let file = if here { "always" } else { "never" };
        let to = Address::of(&url, &self.all_settings(&into)?, false);
        let clone = to
            .tell(self.quick(&into).anywhere(), vec![])
            .silent(patience())
            .env("GIT_PROXY_COMMAND", "")
            .set("protocol.allow", "never")
            .set("protocol.https.allow", "always")
            .set("protocol.ssh.allow", "always")
            .set("protocol.git.allow", "always")
            .set("protocol.file.allow", file)
            .set("protocol.ext.allow", "never")
            .set("protocol.fd.allow", "never")
            .args(["clone", "--progress", "--no-checkout", "--no-recurse-submodules", "--", &to.clean])
            .arg(&half);
        // A folder with the same name can hold unrelated work, or belong to another clone still in progress.
        fs::create_dir(&half).map_err(|e| {
            let text = "Savrion couldn't reserve a temporary folder. Choose another place.";
            other(text, format!("{}: {e}", half.display()))
        })?;
        let watched = clone.watch(stop, |line| {
            if let Some((phase, percent)) = progress(line) {
                heard(phase, percent);
            }
        });
        let gone = |p: Problem| {
            let _ = delete(&half);
            Err(p)
        };
        let (code, said) = match watched {
            Ok(done) => done,
            Err(p) => return gone(p),
        };
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return gone(problem(ProblemKind::Other, "The clone was stopped. Nothing was kept.", None));
        }
        if code != 0 {
            let mut failed = cloning_failed(&said);
            if to.signed() {
                failed.detail = None;
            }
            return gone(failed);
        }
        if let Err(p) = self.check_out(&half).and_then(|()| came_from(&half, &to.clean, &url)) {
            return gone(p);
        }
        // Only a help for the next try.
        let _ = text_file(&half.join(".git").join(DONE), &receipt(&url));
        name_it(&half, &folder, stop, &mut heard)
    }

    /// Git that reaches the internet, and ends by itself when the other side says nothing for a minute: a connection can be
    /// gone without a word. A server that asks for a name or a password on a command line gets none.
    pub(crate) fn quick(&self, dir: &Path) -> crate::run::Run<'static> {
        if !self.programs_allowed(dir) {
            return self
                .git
                .user(dir)
                .set("http.lowSpeedLimit", "1")
                .set("http.lowSpeedTime", "60")
                .set("credential.helper", "")
                .set("core.sshCommand", "ssh")
                .env("GIT_SSH_COMMAND", crate::push::ssh(None).unwrap_or_else(|| "ssh".into()))
                .env("GIT_ASKPASS", "")
                .env("GIT_PROXY_COMMAND", "");
        }
        let asks = ["config", "--get", "core.sshCommand"];
        let own = std::env::var("GIT_SSH_COMMAND").ok();
        let own = own.or_else(|| self.git.user(dir).args(asks).text().ok()).filter(|o| !o.is_empty());
        let git = self.git.user(dir).set("http.lowSpeedLimit", "1").set("http.lowSpeedTime", "60");
        match crate::push::ssh(own.as_deref()) {
            Some(ssh) => git.env("GIT_SSH_COMMAND", ssh),
            None => git,
        }
    }

    /// The files of the clone, without the user's settings: those can name programs (filters such as LFS) that a
    /// `.gitattributes` of the repository would then start. Only the line endings the user wants come along.
    fn check_out(&self, repo: &Path) -> Result<(), Problem> {
        let has = self.git.own(repo).args(["rev-parse", "-q", "--verify", "HEAD^{commit}"]).run()?;
        if has.code != 0 {
            // An empty repository: nothing to check out.
            return Ok(());
        }
        let users = |name: &str| self.git.user(repo).args(["config", "--get", name]).text().ok();
        let mut checkout = self.git.own(repo);
        for name in ["core.autocrlf", "core.eol"] {
            if let Some(value) = users(name).filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric())) {
                checkout = checkout.set(name, &value);
            }
        }
        checkout.args(["reset", "-q", "--hard", "HEAD"]).ok().map(drop)
    }

    /// A new empty folder `<into>/<name>` with Git in it. `commit`: also a first commit with nothing in it, which the user
    /// agreed to. Without it the project works like a folder without Git until the first commit.
    pub fn new_folder(&self, into: &Path, name: &str, commit: bool) -> Result<PathBuf, Problem> {
        let into = plain_path(into)?;
        let fine = |c: char| !c.is_control() && !"<>:\"/\\|?*".contains(c);
        let name = name.trim();
        if name.is_empty() || name.trim_matches('.').is_empty() || !name.chars().all(fine) || name.ends_with('.') {
            return Err(problem(ProblemKind::Other, "This name can't be a folder. Choose another.", None));
        }
        if !into.is_dir() {
            return Err(other("This folder doesn't exist.", into.display()));
        }
        let folder = into.join(name);
        match fs::create_dir(&folder) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let text = "A folder with this name is already there. Choose another name.";
                return Err(problem(ProblemKind::Other, text, Some(folder.display().to_string())));
            }
            Err(e) => return Err(other("Savrion can't make this folder.", e)),
        }
        let made = self.git.user(&folder).args(["init", "--quiet"]).ok().and_then(|_| {
            if !commit {
                return Ok(Vec::new());
            }
            self.git.user(&folder).args(["commit", "--allow-empty", "--quiet", "-m", "First commit"]).run().and_then(
                |out| match out.code {
                    0 => Ok(out.out),
                    _ => Err(first_commit_failed(&out)),
                },
            )
        });
        match made {
            Ok(_) => Ok(folder),
            Err(p) => {
                let _ = delete(&folder);
                Err(p)
            }
        }
    }
}

/// Keep the user's original address when a Git rule redirected the clone, without putting back a sign-in.
fn came_from(repo: &Path, clean: &str, url: &str) -> Result<(), Problem> {
    let url = Address::of(url, &[], false).clean;
    if clean == url {
        return Ok(());
    }
    let file = repo.join(".git").join("config");
    let failed = |e| other("Savrion can't save where this repository came from.", e);
    let text = fs::read_to_string(&file).map_err(failed)?;
    let url = url.replace('\\', "\\\\").replace('"', "\\\"");
    let new = text.replacen(&format!("url = {clean}\n"), &format!("url = \"{url}\"\n"), 1);
    fs::write(&file, new).map_err(failed)
}

fn cloning_failed(said: &str) -> Problem {
    let text = if said.contains("not found") || said.contains("does not appear to be a git repository") {
        "There is no repository at this address, or you may not see it."
    } else if said.contains("Authentication failed") || said.contains("could not read Username") {
        "Git couldn't sign in there. Sign in with Git once in a terminal, then try again."
    } else if said.contains("Could not resolve host") || said.contains("unable to access") {
        "Git can't reach this address. Check the internet connection."
    } else {
        "Git couldn't clone this repository."
    };
    let kind = if text.contains("internet") { ProblemKind::Offline } else { ProblemKind::Git };
    problem(kind, text, Some(said.to_string()))
}

fn first_commit_failed(out: &Out) -> Problem {
    let text = if out.err.contains("user.email") || out.err.contains("Author identity unknown") {
        "Git doesn't know your name and email yet, so it can't make the first commit. The folder was not made."
    } else {
        "Git couldn't make the first commit. The folder was not made."
    };
    problem(ProblemKind::Git, text, Some(out.err.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_older_clones_with_a_possible_sign_in_are_not_reused() {
        let half = tempfile::tempdir().unwrap();
        let url = "https://example.invalid/shop";
        fs::create_dir(half.path().join(".git")).unwrap();
        fs::write(half.path().join(".git").join(DONE), crate::push::place(url)).unwrap();
        assert!(!finished(half.path(), url));
    }

    #[test]
    fn privacy_clone_keeps_the_clean_origin() {
        let repo = tempfile::tempdir().unwrap();
        let config = repo.path().join(".git/config");
        fs::create_dir(config.parent().unwrap()).unwrap();
        for who in ["person:pretend-pass", "pretend-name"] {
            let url = format!("https://{who}@example.invalid/shop");
            let clean = Address::of(&url, &[], false).clean;
            let original = format!("[remote \"origin\"]\n\turl = {clean}\n");
            fs::write(&config, &original).unwrap();
            came_from(repo.path(), &clean, &url).unwrap();
            assert!(fs::read_to_string(&config).unwrap() == original);
        }
    }

    #[test]
    fn privacy_invalid_addresses_do_not_come_back_in_errors() {
        for url in [
            "https://person:pretend-pass@example.invalid/not a repo",
            "https://example.invalid/shop?token=pretend-pass",
            "https://example.invalid/?token=pretend-pass/shop",
            "ssh://person:pretend-pass@example.invalid/shop",
        ] {
            let Err(p) = source(url) else { panic!("accepted an unsafe address") };
            assert!(!format!("{p:?}").contains("pretend-pass"));
        }
    }

    #[test]
    fn addresses_and_names() {
        let ok = |s: &str| source(s).unwrap();
        let web = |url: &str, name: &str| Source { url: url.into(), name: name.into(), here: false };
        assert_eq!(ok("owner/shop"), web("https://github.com/owner/shop", "shop"));
        assert_eq!(ok("https://github.com/owner/shop.git"), web("https://github.com/owner/shop.git", "shop"));
        assert_eq!(ok("git@github.com:owner/shop.git"), web("git@github.com:owner/shop.git", "shop"));
        assert!(ok("file:///C:/repos/shop.git").here);
        if cfg!(windows) {
            assert!(ok(r"C:\repos\shop.git").here);
        } else {
            assert!(ok("/repos/shop.git").here);
            assert!(source(r"C:\repos\shop.git").is_err());
        }
        for no in [
            "",
            "--upload-pack=calc",
            "-u calc",
            "ext::sh -c touch% /tmp/x",
            "ext::sh",
            "EXT::cmd",
            "fd::7",
            "fd::7,8/shop",
            "https://github.com/a::b/shop",
            "ssh://-oProxyCommand=calc/shop",
            "git@-oProxyCommand=calc:shop",
            "http://example.com/shop.git",
            "owner/shop extra",
            "just-a-word",
            "https://github.com/owner/..",
            "C:relative\\shop",
        ] {
            assert!(source(no).is_err(), "{no}");
        }
    }

    #[test]
    fn progress_lines() {
        assert_eq!(
            progress("Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s"),
            Some(("Receiving objects".into(), Some(45)))
        );
        assert_eq!(
            progress("remote: Counting objects: 100% (3/3), done."),
            Some(("Counting objects".into(), Some(100)))
        );
        assert_eq!(progress("Cloning into 'x'..."), None);
        assert_eq!(progress("warning: something: 12%"), None);
    }
}
