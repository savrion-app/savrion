//! What a task changed, on its way between its copy and a folder.

use crate::merge::blobs;
use crate::scan::not_a_name;
use crate::{Git, Put, other};
use protocol::{Id, LeftAlone, Problem};
use std::fs;
use std::io;
use std::path::Path;

const OTHER: &str = "The project has another version of it.";
const LINK: &str = "It isn't a plain file.";

impl Git {
    /// The bytes of what changed in a copy since `from`: as it was, and as it is.
    pub fn take(&self, task: &Id, from: &str) -> Result<(Vec<Put>, Vec<LeftAlone>), Problem> {
        self.take_until(task, from, None)
    }

    /// The same until the snapshot `to`. None: as it is now.
    pub(crate) fn take_until(
        &self,
        task: &Id,
        from: &str,
        to: Option<&str>,
    ) -> Result<(Vec<Put>, Vec<LeftAlone>), Problem> {
        let t = self.task(task)?;
        let now = self.now(&t)?;
        let tree = self.tree(&t);
        let goal = to.map_or(Ok(&now.state), |to| now.state_of(to))?;
        let changed = tree.between(&now.state_of(from)?.raw, &goal.raw)?;
        let file = |mode: &str| mode.starts_with("100");
        let none = |mode: &str| mode.bytes().all(|b| b == b'0');
        let (mut puts, mut left, mut ids) = (vec![], vec![], vec![]);
        for c in &changed {
            if [&c.old_mode, &c.new_mode].iter().any(|m| !file(m) && !none(m)) {
                left.push(LeftAlone { path: c.path.clone(), why: LINK.into() });
                continue;
            }
            for (mode, id) in [(&c.old_mode, &c.old), (&c.new_mode, &c.new)] {
                if file(mode) {
                    ids.push(id.as_str());
                }
            }
            puts.push((c.path.clone(), file(&c.old_mode), file(&c.new_mode), c.new_mode == "100755"));
        }
        let mut bytes = vec![];
        blobs(tree.look(), ids.into_iter(), |_, blob| {
            let mut b = vec![];
            io::Read::read_to_end(blob.ok_or(io::ErrorKind::NotFound)?, &mut b)?;
            bytes.push(b);
            Ok(())
        })?;
        let mut bytes = bytes.into_iter();
        let mut next = |there: bool| if there { bytes.next() } else { None };
        let put = |(path, was, is, program)| Put { path, before: next(was), after: next(is), program };
        let puts = puts.into_iter().map(put).collect();
        Ok((puts, left))
    }

    /// Puts changes from a folder in a copy that was made just now. All of them or none: then it says which can't. `look`:
    /// changes nothing.
    pub fn give(&self, task: &Id, files: Vec<Put>, look: bool) -> Result<Vec<LeftAlone>, Problem> {
        let t = self.task(task)?;
        let failed = |e: io::Error| other("Savrion can't write in the copy of this task.", e);
        let (mut goals, mut left) = (vec![], vec![]);
        for f in files {
            let mut no = |why: &str| left.push(LeftAlone { path: f.path.clone(), why: why.into() });
            let full = t.copy.join(&f.path);
            if !plain_way(&t.copy, &f.path) {
                no(LINK);
                continue;
            }
            // A change belongs to a file.
            if fs::symlink_metadata(&full).is_ok_and(|m| !m.is_file()) {
                no(LINK);
                continue;
            }
            let is = match fs::read(&full) {
                Ok(b) => Some(b),
                Err(_) if fs::symlink_metadata(&full).is_err() => None,
                Err(_) => {
                    no(LINK);
                    continue;
                }
            };
            let (mut before, mut after) = (f.before, f.after);
            if let (Some(is), Some(b)) = (&is, &mut before) {
                // On Windows the folder often has other line ends than the copy.
                if !is.contains(&b'\r') && b.contains(&b'\r') {
                    *b = without_returns(b);
                    after = after.map(|a| without_returns(&a));
                }
            }
            if is == after {
                continue;
            }
            if is == before {
                goals.push((f.path, after, f.program));
                continue;
            }
            let mixed = match (&is, &before, &after) {
                (Some(is), Some(b), Some(a)) => self.mix_bytes(&t.snaps, is, b, a)?,
                _ => None,
            };
            match mixed {
                Some(m) => goals.push((f.path, Some(m), f.program)),
                None => no(OTHER),
            }
        }
        if look || !left.is_empty() {
            return Ok(left);
        }
        for (path, goal, program) in goals {
            let full = t.copy.join(&path);
            match goal {
                Some(bytes) => {
                    fs::create_dir_all(full.parent().unwrap_or(&full)).map_err(failed)?;
                    fs::write(&full, bytes).map_err(failed)?;
                    if program {
                        fs::File::open(&full).and_then(|f| crate::sys::set_program(&f, true)).map_err(failed)?;
                    }
                }
                None => fs::remove_file(&full).map_err(failed)?,
            }
        }
        Ok(left)
    }

    /// The copy and its snapshots go, and the task stays: it works somewhere else now.
    pub fn drop_copy(&self, task: &Id) -> Result<(), Problem> {
        let _hold = self.hold("task", task)?;
        self.gone(task)
    }

    /// The change from `base` to `to`, put on `on`. None: not a text, or both changed the same lines.
    fn mix_bytes(&self, dir: &Path, on: &[u8], base: &[u8], to: &[u8]) -> Result<Option<Vec<u8>>, Problem> {
        if [on, base, to].iter().any(|b| b.contains(&0)) {
            return Ok(None);
        }
        let names = ["mix.on", "mix.base", "mix.to"].map(|n| dir.join(n));
        for (path, b) in names.iter().zip([on, base, to]) {
            fs::write(path, b).map_err(|e| other("Savrion can't save in its own folder.", e))?;
        }
        let out = self.git.own(dir).args(["merge-file", "-p", "-q"]).args(&names).run()?;
        names.iter().for_each(|n| drop(fs::remove_file(n)));
        Ok((out.code == 0).then_some(out.out))
    }
}

/// If nothing on the way to this file is a link or a file.
fn plain_way(top: &Path, path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let fine = |p: &&str| !not_a_name(p) && !p.contains(['\\', ':']);
    let mut at = top.to_path_buf();
    let folders = &parts[..parts.len() - 1];
    parts.iter().all(fine)
        && folders.iter().all(|p| {
            at.push(p);
            fs::symlink_metadata(&at).map_or(true, |m| m.is_dir())
        })
}

pub(crate) fn without_returns(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if *b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            out.push(*b);
        }
    }
    out
}

/// Reading such a file would download it.
pub fn only_online(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| crate::desk::online(&m))
}
