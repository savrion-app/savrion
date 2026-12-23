//! The change of a task, put into what a branch has. For a commit in the user's folder, and for a pull request from it.

use super::Room;
use super::book::{Has, Known, Side, nanos, now};
use super::store::From;
use crate::other;
use crate::run::Run;
use protocol::Problem;
use std::collections::{HashMap, HashSet};

/// `<mode> <object>`. None: no such file.
pub type There = Option<String>;

/// A file, what the branch has for it, and the change: from the first side to the second.
pub struct Want<'a> {
    pub path: &'a str,
    pub on: There,
    pub before: Side,
    pub after: Side,
}

impl Room<'_> {
    /// What the branch gets for each of these. None: the same lines have other changes there. `git`: the user's, because the
    /// line ends and filters of the project count. Hundreds of files take a few processes together.
    pub fn blend(&self, git: &dyn Fn() -> Run<'static>, wants: &[Want]) -> Result<Vec<Option<There>>, Problem> {
        let parts = |on: &There| {
            let (mode, id) = on.as_deref().and_then(|o| o.split_once(' ')).unwrap_or(("100644", ""));
            (mode.to_string(), id.to_string())
        };
        let mut ons: Vec<(String, String)> = wants.iter().map(|w| parts(&w.on)).collect();
        // A new file that is a program in the folder is one in the commit too.
        for (on, w) in ons.iter_mut().zip(wants).filter(|(_, w)| w.on.is_none()) {
            if self.book.table().get(w.path).is_some_and(|k| k.program) {
                on.0 = "100755".into();
            }
        }
        let plain = |i: usize| ons[i].0.starts_with("100");
        let have: Vec<usize> = (0..wants.len()).filter(|i| plain(*i) && !ons[*i].1.is_empty()).collect();
        let above = self.above()?;
        let asks: Vec<(&str, String)> =
            have.iter().map(|i| (ons[*i].1.as_str(), format!("{above}{}", wants[*i].path))).collect();
        let mut is: Vec<Side> = wants.iter().map(|_| Side::Gone).collect();
        let kept = self.keep(as_in_folder(git, &asks)?.into_iter().map(From::Bytes).collect())?;
        for (i, k) in have.iter().zip(kept) {
            is[*i] = k.has.map_or_else(Side::Not, Side::Blob);
        }

        let mut all: Vec<Option<There>> = vec![None; wants.len()];
        let mut write = vec![];
        for (i, w) in wants.iter().enumerate().filter(|(i, _)| plain(*i)) {
            let Ok((goal, _)) = self.back(&[(w.after.clone(), w.before.clone())], &is[i])? else { continue };
            match goal {
                _ if goal == is[i] => all[i] = Some(w.on.clone()),
                Side::Blob(id) => write.push((i, id)),
                _ => all[i] = Some(None),
            }
        }
        // A file that is like this in the folder: Git can read it there, all of them in one go.
        let same = |path: &str, id: &str| {
            let known = self.book.table().get(path)?;
            let Known { time, size, has: Has::Own(has), .. } = known else { return None };
            let m = std::fs::symlink_metadata(self.top.join(path)).ok()?;
            let fits = has == id && m.is_file() && m.len() == *size && m.modified().map_or(0, nanos) == *time;
            (fits && !path.contains('\n')).then_some(())
        };
        let (there, mut rest): (Vec<_>, Vec<_>) =
            write.into_iter().partition(|(i, id)| same(wants[*i].path, id).is_some());
        if !there.is_empty() {
            // From the top of the repository, also when this folder is only a part of it.
            let names: String = there.iter().map(|(i, _)| format!("{above}{}\n", wants[*i].path)).collect();
            let ids = git().args(["hash-object", "-w", "--stdin-paths"]).input(names).text()?;
            let ids: Vec<&str> = ids.lines().collect();
            for (n, (i, id)) in there.into_iter().enumerate() {
                match ids.get(n).filter(|_| same(wants[i].path, &id).is_some()) {
                    Some(blob) => all[i] = Some(Some(format!("{} {blob}", ons[i].0))),
                    // It changed while Git read it.
                    None => rest.push((i, id)),
                }
            }
        }
        let bytes = self.bytes(&rest.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>())?;
        for ((i, _), bytes) in rest.into_iter().zip(bytes) {
            let hash = ["hash-object", "-w", "--stdin", &format!("--path={}", wants[i].path)];
            let blob = git().args(hash).input(bytes).text()?;
            all[i] = Some(Some(format!("{} {blob}", ons[i].0)));
        }
        Ok(all)
    }
}

/// These objects as the files would be in the folder, so with the line ends of the user.
fn as_in_folder(git: &dyn Fn() -> Run<'static>, asks: &[(&str, String)]) -> Result<Vec<Vec<u8>>, Problem> {
    if asks.is_empty() {
        return Ok(vec![]);
    }
    // Git says how large an object is before its filters, not after them. So a line that is in no file ends each one.
    let mark = format!("savrion-{}-{}", now(), std::process::id());
    let names: String = asks.iter().map(|(id, path)| format!("{id} {path}\n")).collect();
    let out = git().args(["cat-file", &format!("--batch=%(objectname) {mark}"), "--filters"]).input(names).ok()?;
    let odd = || other("Savrion can't read a file from Git.", "cat-file gave something else");
    let mut rest = &out[..];
    let mut all = vec![];
    for (n, (id, _)) in asks.iter().enumerate() {
        let head = format!("{id} {mark}\n");
        rest = rest.strip_prefix(head.as_bytes()).ok_or_else(odd)?;
        let end = match asks.get(n + 1) {
            Some((next, _)) => find(rest, format!("\n{next} {mark}\n").as_bytes()).ok_or_else(odd)?,
            None => rest.len().checked_sub(1).ok_or_else(odd)?,
        };
        all.push(rest[..end].to_vec());
        rest = &rest[end + 1..];
    }
    Ok(all)
}

fn find(all: &[u8], part: &[u8]) -> Option<usize> {
    let mut at = 0;
    // Only where a line ends, so a large file takes no time.
    while let Some(n) = all[at..].iter().position(|b| *b == b'\n') {
        if all[at + n..].starts_with(part) {
            return Some(at + n);
        }
        at += n + 1;
    }
    None
}

/// Of these files, the ones whose bytes the project keeps outside Git (LFS and the like).
pub fn elsewhere(git: &dyn Fn() -> Run<'static>, paths: &[&str]) -> Result<std::collections::HashSet<String>, Problem> {
    if paths.is_empty() {
        return Ok(Default::default());
    }
    let says = git().args(["check-attr", "-z", "--stdin", "filter"]).names(paths).list()?;
    let set = says.chunks_exact(3).filter(|c| !["unspecified", "unset"].contains(&c[2].as_str()));
    Ok(set.map(|c| c[0].clone()).collect())
}

/// The files that Git has a conflict in, from `ls-files -s`.
pub fn conflicts(list: &[String]) -> HashSet<&str> {
    let one = |l: &'_ String| {
        let (info, _) = l.split_once('\t')?;
        (!info.ends_with(" 0")).then_some(info.len() + 1)
    };
    list.iter().filter_map(|l| one(l).map(|at| &l[at..])).collect()
}

/// If this file is in another repository, such as a submodule. Only that one can have it.
pub fn under_another(on: &HashMap<&str, There>, path: &str) -> bool {
    let repository = |t: &There| t.as_ref().is_some_and(|t| t.starts_with("160000"));
    let ends = path.match_indices('/').map(|(i, _)| i).chain([path.len()]);
    ends.into_iter().any(|i| on.get(&path[..i]).is_some_and(repository))
}

/// Of these new or changed files, the ones that can't be where they go: there's a file where they need a folder, or the
/// other way around. `goes`: what is taken away at the same time.
pub fn taken<'p>(
    on: &HashMap<&str, There>,
    goes: &HashSet<String>,
    paths: impl Iterator<Item = &'p str>,
) -> HashSet<String> {
    let mut folders: HashSet<&str> = HashSet::new();
    for name in on.keys().filter(|n| !goes.contains(**n)) {
        let mut rest = *name;
        while let Some((up, _)) = rest.rsplit_once('/') {
            if !folders.insert(up) {
                break;
            }
            rest = up;
        }
    }
    let file = |p: &str| on.contains_key(p) && !goes.contains(p);
    let no = |p: &&str| folders.contains(p) || p.match_indices('/').any(|(i, _)| file(&p[..i]));
    paths.filter(no).map(String::from).collect()
}

/// `<mode> <type> <object>\t<name>` or `<mode> <object> <stage>\t<name>` by name.
pub fn by_name(list: &[String]) -> HashMap<&str, There> {
    let one = |l: &'_ String| -> Option<(usize, There)> {
        let (info, _) = l.split_once('\t')?;
        let mut words = info.split(' ').filter(|w| !["blob", "commit"].contains(w));
        Some((info.len() + 1, Some(format!("{} {}", words.next()?, words.next()?))))
    };
    list.iter().filter_map(|l| one(l).map(|(at, there)| (&l[at..], there))).collect()
}
