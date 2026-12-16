//! What a clone lacks: large files that are kept elsewhere (Git LFS), and other repositories inside it (submodules). Both
//! come from places that the repository names, so they're only fetched after the user saw those and said yes.

use crate::start::progress;
use crate::{Git, other, plain_path, problem};
use protocol::{Extras, Problem, ProblemKind, Project};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// How a file begins that only says where the real one is.
const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/";

impl Git {
    /// Only reads, and opens no file that is only online: those are never placeholders.
    pub fn extras(&self, project: &Project) -> Result<Extras, Problem> {
        let top = plain_path(Path::new(&project.folder))?;
        let git = || self.git.user(&top);
        let nothing = Extras { large: 0, inside: 0, from: vec![], lfs: true };
        if project.base.is_none() {
            return Ok(nothing);
        }
        let large = git().args(["ls-files", "-z", "--", ":(attr:filter=lfs)"]).list()?;
        let large = large.iter().filter(|f| is_pointer(&top.join(f))).count() as u32;
        let inside = git().args(["ls-files", "-s", "-z"]).list()?;
        let empty = |f: &str| std::fs::read_dir(top.join(f)).map_or(true, |mut d| d.next().is_none());
        let inside: Vec<&str> =
            inside.iter().filter_map(|l| l.strip_prefix("160000 ")?.split_once('\t')).map(|l| l.1).collect();
        let inside: Vec<&str> = inside.into_iter().filter(|f| empty(f)).collect();
        if large == 0 && inside.is_empty() {
            return Ok(nothing);
        }
        let remotes = self.remotes(project)?;
        let origin = remotes.iter().find(|(n, _)| n == "origin").or(remotes.first()).map(|r| r.1.clone());
        let mut from: Vec<String> = vec![];
        let mut add = |url: &str| {
            let place = plain_place(url, origin.as_deref());
            if !from.contains(&place) {
                from.push(place);
            }
        };
        // A file of the repository, and not settings: Git reads only what is asked, and follows no `include` in it.
        let says = |file: &str, what: &str| {
            let out = git().args(["config", "-f", file, "-z", "--get-regexp", what]).run();
            let out = out.map(|o| crate::run::split(&o.out)).unwrap_or_default();
            out.into_iter().filter_map(|l| Some(l.split_once('\n')?.1.to_string())).collect::<Vec<_>>()
        };
        if large > 0 {
            match says(".lfsconfig", "^lfs\\.url$").first() {
                Some(url) => add(url),
                None => origin.iter().for_each(|url| add(url)),
            }
        }
        if !inside.is_empty() {
            says(".gitmodules", "^submodule\\..*\\.url$").iter().for_each(|url| add(url));
        }
        let lfs = large == 0 || (self.programs_allowed(&top) && git().args(["lfs", "version"]).run()?.code == 0);
        Ok(Extras { large, inside: inside.len() as u32, from, lfs })
    }

    /// Fetches them into the user's folder. `heard`: how far it is, as for a clone.
    pub fn get_extras(
        &self,
        project: &Project,
        stop: &AtomicBool,
        mut heard: impl FnMut(String, Option<u8>),
    ) -> Result<Extras, Problem> {
        let top = plain_path(Path::new(&project.folder))?;
        if !self.programs_allowed(&top) {
            return Err(problem(
                ProblemKind::Git,
                "Git is restricted here. Get large files and linked projects with Git yourself.",
                None,
            ));
        }
        let lacks = self.extras(project)?;
        // The same protocols as a clone, so a repository can't name a program or a folder on this computer. As variables:
        // Git starts another Git for what is inside, and that one gets none of the settings of a command line.
        let git = || {
            let git = self.quick(&top).env("GIT_PROXY_COMMAND", "").env("GIT_ALLOW_PROTOCOL", "https:ssh:git");
            git.env("GIT_HTTP_LOW_SPEED_LIMIT", "1").env("GIT_HTTP_LOW_SPEED_TIME", "60")
        };
        let mut run = |git: crate::run::Run<'_>, what: &str| {
            heard(what.into(), None);
            let (code, said) = git.watch(stop, |line| {
                if let Some((_, percent)) = progress(line) {
                    heard(what.into(), percent);
                }
            })?;
            if stop.load(Ordering::Relaxed) {
                return Err(problem(ProblemKind::Other, "You stopped this. What was already here stays.", None));
            }
            match code {
                0 => Ok(()),
                _ => Err(other("Git couldn't get all of it.", said)),
            }
        };
        if lacks.inside > 0 {
            let ask = ["submodule", "update", "--init", "--progress", "--recommend-shallow"];
            run(git().args(ask), "Getting the other repositories")?;
        }
        if lacks.large > 0 && lacks.lfs {
            run(git().args(["lfs", "pull"]), "Getting the large files")?;
        }
        self.extras(project)
    }
}

fn is_pointer(file: &Path) -> bool {
    // A placeholder is about 130 bytes. Reading a file that is only online would fetch it.
    if !std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file() && m.len() <= 1024) {
        return false;
    }
    let mut start = vec![];
    let read = std::fs::File::open(file).and_then(|f| f.take(POINTER.len() as u64).read_to_end(&mut start));
    read.is_ok() && start == POINTER
}

/// `github.com/owner/name` for the user, without a name or password in it.
fn plain_place(url: &str, origin: Option<&str>) -> String {
    if url.starts_with("./") || url.starts_with("../") {
        // From the place of the repository itself.
        let mut base = plain_place(origin.unwrap_or_default(), None);
        let mut rest = url;
        loop {
            if let Some(r) = rest.strip_prefix("../") {
                base.truncate(base.rfind('/').unwrap_or(0));
                rest = r;
            } else if let Some(r) = rest.strip_prefix("./") {
                rest = r;
            } else {
                break;
            }
        }
        return format!("{base}/{}", rest.trim_end_matches(".git"));
    }
    let (after, scheme) = url.split_once("://").map_or((url, false), |(_, r)| (r, true));
    let (host, path) = after.split_once(if scheme { '/' } else { ':' }).unwrap_or((after, ""));
    if !scheme && (path.is_empty() || host.len() == 1) {
        return url.to_string();
    }
    let host = host.rsplit('@').next().unwrap_or(host);
    format!("{host}/{}", path.trim_start_matches('/').trim_end_matches('/').trim_end_matches(".git"))
}

#[cfg(test)]
mod tests {
    use super::plain_place;

    #[test]
    fn places_as_people_know_them() {
        let origin = Some("https://me:secret@github.com/owner/app.git");
        for (url, place) in [
            ("https://me:secret@github.com/a/b.git", "github.com/a/b"),
            ("git@github.com:a/b.git", "github.com/a/b"),
            ("ssh://git@host.example/a/b", "host.example/a/b"),
            ("../lib.git", "github.com/owner/lib"),
            ("../../other/lib", "github.com/other/lib"),
            ("C:\\here\\b", "C:\\here\\b"),
        ] {
            assert_eq!(plain_place(url, origin), place);
        }
    }
}
