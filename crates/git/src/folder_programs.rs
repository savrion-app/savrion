//! Decisions belong to this folder and this set of local Git programs.
//! Neither the commands nor any credentials in their arguments go to the window or disk.
use crate::{Git, other, plain_path, problem, wait};
use protocol::{Problem, ProblemKind};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

struct Programs {
    folder: PathBuf,
    file: PathBuf,
    stamp: String,
    names: BTreeSet<String>,
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn label(key: &str, value: &str) -> Option<String> {
    let section = key.split('.').next()?;
    if value.is_empty() || (matches!(section, "alias" | "submodule") && !value.starts_with('!')) {
        return None;
    }
    if (section == "pager" || key == "core.fsmonitor")
        && matches!(value.to_ascii_lowercase().as_str(), "true" | "false" | "yes" | "no" | "0" | "1" | "on" | "off")
    {
        return None;
    }
    let what = match section {
        "credential" => return Some("A helper that can handle your Git sign-in".into()),
        "filter" => "When Git reads or saves files",
        "diff" | "difftool" => "When Git compares files",
        "merge" | "mergetool" => "When Git combines changes",
        "gpg" => "When Git signs or checks a signature",
        "hook" => "A command Git runs on an event",
        "alias" => "A shortcut that runs a command",
        "lfs" => "When Git transfers large files",
        "submodule" => "When Git updates another project",
        "remote" => "When Git connects to another computer",
        "pager" => "When Git displays results",
        _ => match key {
            "core.hookspath" => "A custom folder of Git scripts",
            "core.fsmonitor" => "A program that watches files",
            "core.sshcommand" | "core.gitproxy" => "When Git connects to another computer",
            "core.askpass" => "A program that asks for a password",
            "core.pager" => "When Git displays results",
            "core.alternaterefscommand" => "When Git looks for other versions",
            _ => "When Git opens an editor",
        },
    };
    let safe = key.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    Some(format!("{what} ({})", if safe { key } else { section }))
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

impl Programs {
    fn choice(&self) -> Option<bool> {
        if self.names.is_empty() {
            return Some(true);
        }
        let (stamp, trust): (String, bool) = computer::load(&self.file)?;
        (stamp == self.stamp).then_some(trust)
    }
}

impl Git {
    fn programs(&self, folder: &Path) -> Result<Programs, Problem> {
        let folder = plain_path(folder)?;
        let id = hash(folder.to_string_lossy().as_bytes());
        let file = self.data.join("folder-programs").join(format!("{id}.json"));
        let mut names = BTreeSet::new();
        let git = || self.git.user(&folder);
        // Both at once: starting Git takes longer than what it does here, and an agent waits for the answer.
        let work = wait::now();
        let ask = ["config", "--show-scope", "--includes", "-z", "--get-regexp", computer::GIT_PROGRAMS];
        let (dir, cfg) = std::thread::scope(|s| {
            let cfg = s.spawn(|| wait::during(work, || git().args(ask).run()));
            let dir = git().args(["rev-parse", "--path-format=absolute", "--git-common-dir"]).run();
            (dir, cfg.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
        });
        let dir = dir?;
        if dir.code != 0 {
            if dir.err.contains("not a git repository") {
                return Ok(Programs { folder, file, names, stamp: id });
            }
            return Err(crate::run::failed(" rev-parse", &dir));
        }
        let common = PathBuf::from(String::from_utf8_lossy(&dir.out).trim_end());
        let cfg = cfg?;
        if !matches!(cfg.code, 0 | 1) {
            return Err(problem(ProblemKind::Git, "Git couldn't check the programs in this folder.", None));
        }
        let mut digest = Sha256::new();
        digest.update(id);
        digest.update(&dir.out);
        let mut parts = cfg.out.split(|b| *b == 0);
        while let (Some(scope), Some(line)) = (parts.next(), parts.next()) {
            if scope != b"local" && scope != b"worktree" {
                continue;
            }
            digest.update(line);
            digest.update([0]);
            let line = String::from_utf8_lossy(line);
            if let Some((key, value)) = line.split_once('\n')
                && let Some(name) = label(key, value)
            {
                names.insert(name);
            }
        }
        let hooks = common.join("hooks");
        let failed = |e| other("Git couldn't check the scripts in this folder.", e);
        let mut scripts = Vec::new();
        match fs::symlink_metadata(&hooks) {
            Ok(meta) if is_link(&meta) => {
                names.insert("A linked folder of Git scripts".into());
                digest.update(b"linked-hooks\0");
                digest.update(fs::read_link(&hooks).map_err(failed)?.as_os_str().as_encoded_bytes());
            }
            Ok(_) => {
                for item in fs::read_dir(&hooks).map_err(failed)? {
                    let item = item.map_err(failed)?;
                    let name = item.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".sample") || item.file_type().map_err(failed)?.is_dir() {
                        continue;
                    }
                    scripts.push((name, item.path()));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(failed(e)),
        }
        scripts.sort();
        for (name, path) in scripts {
            digest.update(name.as_bytes());
            digest.update([0]);
            let meta = fs::symlink_metadata(&path).map_err(failed)?;
            if meta.is_file() && !is_link(&meta) {
                let mut script = fs::File::open(&path).map_err(failed)?;
                let mut content = Sha256::new();
                let mut chunk = [0; 8192];
                loop {
                    let n = std::io::Read::read(&mut script, &mut chunk).map_err(failed)?;
                    if n == 0 {
                        break;
                    }
                    content.update(&chunk[..n]);
                }
                digest.update(content.finalize());
            } else {
                digest.update(fs::read_link(path).map_err(failed)?.as_os_str().as_encoded_bytes());
            }
            let action = match name.as_str() {
                "pre-commit" => "Before saving a commit",
                "post-commit" => "After saving a commit",
                "pre-push" => "Before sending changes",
                "post-checkout" => "After switching versions",
                "post-merge" => "After merging changes",
                _ => "Git script",
            };
            names.insert(format!("{action} ({name})"));
        }
        let stamp = hash(&digest.finalize());
        Ok(Programs { folder, file, stamp, names })
    }

    pub fn programs_allowed(&self, folder: &Path) -> bool {
        self.programs(folder).is_ok_and(|p| p.choice() == Some(true))
    }

    pub fn ask_programs(&self, folder: &Path) -> Result<(), Problem> {
        let p = self.programs(folder)?;
        if p.choice().is_some() {
            return Ok(());
        }
        let details = serde_json::json!({"folder": p.folder, "stamp": p.stamp, "programs": p.names});
        Err(problem(ProblemKind::FolderPrograms, "Do you trust this folder?", Some(details.to_string())))
    }

    pub fn allow_programs(&self, folder: &Path, stamp: &str, trust: bool) -> Result<(), Problem> {
        let p = self.programs(folder)?;
        if p.names.is_empty() || p.stamp != stamp {
            return Err(problem(
                ProblemKind::FolderBusy,
                "The folder changed. Add it again to check its programs.",
                None,
            ));
        }
        let json = serde_json::json!([p.stamp, trust]).to_string();
        computer::save(&p.file, json.as_bytes()).map_err(|e| other("Savrion couldn't save your choice.", e))
    }
}
