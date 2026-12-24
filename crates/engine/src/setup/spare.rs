//! Installed packages that are kept ready for the next task, so `npm ci` doesn't run again while the lock file is the same.
//!
//! A spare is made by the same command that the user confirmed, in a folder of ours with only `package.json`, the lock
//! file and `.npmrc` in it. So no agent was ever near it, and a task moves the whole folder to its copy: no file is ever
//! shared between two tasks or with the user. Hard links would be faster to make, but then a change in one task changes
//! the others. Only for `npm ci`, because of it the result is known from the files alone.

use super::runs::{in_folder, runs};
use super::{on_path, plain_name, within};
use agents::Place;
use protocol::Id;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tokio::sync::{Mutex, Notify};

/// What isn't used for this long goes.
const KEEP: Duration = Duration::from_secs(30 * 86_400);
const LOCKS: [&str; 2] = ["package-lock.json", "npm-shrinkwrap.json"];

/// Held while one is made. They're for later, so they can wait for each other.
static ONE: Mutex<()> = Mutex::const_new(());

/// Everything that decides what is in `node_modules`. The whole texts, so nothing else can pass for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    project: Id,
    /// The folder of the packages, from the top.
    dir: String,
    command: String,
    files: BTreeMap<String, String>,
    /// The Node.js of this computer: packages can be built for exactly that one.
    node: String,
}

/// None: this step isn't an `npm ci` whose result depends on these files alone.
pub fn key(project: &Id, top: &Path, step: &str) -> Option<Key> {
    let (dir, command) = in_folder(step);
    let plain = command
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b" -=".contains(&b));
    if !plain || !command.starts_with("npm ci") {
        return None;
    }
    let files: BTreeMap<String, String> = ["package.json", ".npmrc", LOCKS[0], LOCKS[1]]
        .into_iter()
        .filter_map(|name| Some((name.to_string(), text(top, &within(&dir, name))?)))
        .collect();
    let json = |name: &str| serde_json::from_str::<Value>(files.get(name)?).ok();
    let lock = LOCKS.iter().find_map(|l| json(l))?;
    let own = json("package.json")?;
    // Packages that are a folder of the project itself are links into it.
    let here =
        |p: &Value| p["link"] == true || p["resolved"].as_str().is_some_and(|r| !r.contains("://"));
    if own.get("workspaces").is_some() || lock["packages"].as_object()?.values().any(here) {
        return None;
    }
    // The project's own scripts need the project. Husky alone does nothing here: see `HUSKY` in `task/ready.rs`.
    let script = runs(top, step).remove(&within(&dir, "package.json"));
    let harmless = [
        "prepare: husky",
        "prepare: husky install",
        "prepare: husky || true",
    ];
    if script.is_some_and(|s| !harmless.contains(&s.as_str())) {
        return None;
    }
    let node = on_path("node")?;
    let m = std::fs::metadata(&node).ok()?;
    let changed = m
        .modified()
        .ok()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?;
    Some(Key {
        project: project.clone(),
        dir,
        command: command.into(),
        node: format!("{} {} {}", node.display(), m.len(), changed.as_secs()),
        files,
    })
}

fn text(top: &Path, name: &str) -> Option<String> {
    if !plain_name(name) || agents::place(top, name) != Place::Inside {
        return None;
    }
    computer::read_plain_text(&top.join(name)).ok()
}

/// The key as it is kept: without the lines of `.npmrc` that can hold a token.
pub(super) fn kept(key: &Key) -> Key {
    let mut key = key.clone();
    if let Some(npmrc) = key.files.get_mut(".npmrc") {
        let secret = |l: &str| {
            ["auth", "token", "password"]
                .iter()
                .any(|w| l.to_lowercase().contains(w))
        };
        *npmrc = npmrc
            .lines()
            .filter(|l| !secret(l))
            .collect::<Vec<_>>()
            .join("\n");
    }
    key
}

fn all(data: &Path) -> Vec<(PathBuf, Option<Key>)> {
    let folders = std::fs::read_dir(data.join("ready"))
        .into_iter()
        .flatten()
        .flatten();
    let key = |p: &Path| serde_json::from_slice(&std::fs::read(p.join("made.json")).ok()?).ok();
    folders
        .map(|f| (key(&f.path()), f.path()))
        .map(|(k, p)| (p, k))
        .collect()
}

/// Moves the packages to the copy, if they're ready. False: install them.
pub fn take(data: &Path, key: &Key, top: &Path) -> bool {
    let to = top.join(&key.dir).join("node_modules");
    let name = within(&key.dir, "node_modules");
    if agents::place(top, &name) != Place::Inside || std::fs::symlink_metadata(&to).is_ok() {
        return false;
    }
    let key = kept(key);
    all(data)
        .into_iter()
        .filter(|(_, k)| k.as_ref() == Some(&key))
        .any(|(spare, _)| {
            // Two tasks can come for it at the same moment. Windows gives it to one.
            let got = computer::rename(spare.join("node_modules"), &to).is_ok();
            if got {
                let _ = std::fs::remove_dir_all(&spare);
            }
            got
        })
}

/// Makes one for the next task, after everything else on this computer, and drops the older one of the same folder.
pub async fn make(data: &Path, key: Key, step_env: &[(&str, &str)]) {
    let _one = ONE.lock().await;
    let mark = kept(&key);
    let old = all(data);
    if old.iter().any(|(_, k)| k.as_ref() == Some(&mark)) {
        return;
    }
    let same = |k: &&Key| k.project == mark.project && k.dir == mark.dir;
    for (path, _) in old
        .iter()
        .filter(|(_, k)| k.as_ref().filter(same).is_some())
    {
        remove(path);
    }
    let folder = data.join("ready").join(crate::time::new_id());
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(&folder)?;
        for (name, text) in &key.files {
            std::fs::write(folder.join(name), text)?;
        }
        Ok(())
    };
    let mut made = write().is_ok();
    if made {
        let never = Notify::new();
        let ran = agents::run::step(&folder, &key.command, step_env, true, &never, |_| {}).await;
        made = ran.code == Some(0) && ran.ended.is_none();
    }
    // `.npmrc` can hold a token, so it doesn't stay.
    let _ = std::fs::remove_file(folder.join(".npmrc"));
    let finish = || -> std::io::Result<()> {
        // With nothing to install there is no folder.
        std::fs::metadata(folder.join("node_modules"))?;
        std::fs::write(folder.join("made.json"), serde_json::to_vec(&mark)?)
    };
    if !made || finish().is_err() {
        remove(&folder);
    }
}

fn remove(path: &Path) {
    // First the mark, so half of it is never taken for a whole one.
    let _ = std::fs::remove_file(path.join("made.json"));
    let _ = std::fs::remove_dir_all(path);
}

pub fn forget(data: &Path, project: &Id) {
    let of = |k: &Key| k.project == *project;
    for (path, _) in all(data).iter().filter(|(_, k)| k.as_ref().is_some_and(of)) {
        remove(path);
    }
}

/// Now and then: half ones, and those that no task used for a long time.
pub fn clean(data: &Path) {
    let Ok(_one) = ONE.try_lock() else {
        return;
    };
    for (path, key) in all(data) {
        let made = std::fs::metadata(path.join("made.json"))
            .and_then(|m| m.modified())
            .ok();
        let old = made
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|e| e > KEEP);
        if key.is_none() || old {
            remove(&path);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn a_pipe_is_not_a_lock_file() {
        let tmp = tempfile::tempdir().unwrap();
        crate::fifo::make(&tmp.path().join("package-lock.json"));
        let text = move || super::text(tmp.path(), "package-lock.json");
        assert_eq!(crate::fifo::in_time(text), None);
    }
}
