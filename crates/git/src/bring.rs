//! What is new on GitHub comes into the user's own folder: into the branch that is open there. All of it or nothing. When
//! it clashes with commits of the user, or with work they didn't commit, nothing changes and they hear which files.

use crate::merge::{moved, named, who};
use crate::oldmerge::{self, Rules, Three};
use crate::push::Net;
use crate::run;
use crate::tree::{Tree, point};
use crate::{Git, plain_path, problem};
use protocol::{Problem, ProblemKind, Project};
use std::path::Path;

/// What came.
#[derive(Debug, Clone, PartialEq)]
pub struct Brought {
    pub commits: u32,
    pub files: u32,
    /// Such as `origin/main`.
    pub from: String,
}

impl Git {
    pub fn bring(&self, project: &Project, net: &Net) -> Result<Brought, Problem> {
        if project.base.is_none() {
            return Err(problem(ProblemKind::Git, "This folder has no Git, so there is nothing to get.", None));
        }
        let hold = self.hold("project", &project.id)?;
        self.repair_held(project, &hold)?;
        self.prepare_mirror(project)?;
        let top = plain_path(Path::new(&project.folder))?;
        let settings = self.settings(Path::new(&project.folder))?;
        let branch = self.open_ref(&top)?.unwrap_or_default();
        if branch.is_empty() {
            return Err(problem(ProblemKind::Git, "No branch is open in this folder. Open one first.", None));
        }
        let none = || {
            let text = format!("Git doesn't know where {branch} is on GitHub. Push it once, with Git itself.");
            problem(ProblemKind::Git, &text, None)
        };
        // Git writes the names of settings in small letters, but not the name of the branch in the middle.
        let of = |what: &str| settings.get(&format!("branch.{branch}.{what}"));
        let remote = of("remote").ok_or_else(none)?;
        let there = of("merge").and_then(|m| m.strip_prefix("refs/heads/")).ok_or_else(none)?;
        crate::branch_name(there)?;
        let url = self.remotes(project)?.into_iter().find(|(n, _)| n == remote).map(|(_, url)| url).ok_or_else(none)?;
        let from = format!("{remote}/{there}");

        let tip = self.fetch(project, &branch, &hold)?;
        let mirror = self.mirror(project);
        self.get(&mirror, net, &url, &[format!("+refs/heads/{there}:{NEW}")], &hold)?;
        let tree: Tree = self.folder_tree(project, &settings, &hold)?;
        let ask = ["rev-parse", NEW, &format!("{NEW}^{{tree}}")];
        let said = tree.look().args(ask).text()?;
        let (new, new_tree) = said.split_once('\n').map(|(a, b)| (a.trim(), b.trim())).unwrap_or_default();
        let count = |range: String| -> Result<u32, Problem> {
            Ok(tree.look().args(["rev-list", "--count", &range]).text()?.trim().parse().unwrap_or(0))
        };
        let commits = count(format!("{}..{new}", tip.commit))?;
        let own = count(format!("{new}..{}", tip.commit))?;
        let mut files = 0;
        if commits > 0 {
            // Without commits of the user the branch only moves on.
            let (commit, merged) = match own {
                0 => (new.to_string(), new_tree.to_string()),
                _ => {
                    let (merged, clean, names) = if oldmerge::wanted(&tree) {
                        let three = Three { base: None, ours: &tip.commit, theirs: new };
                        let rules = Rules { outside: tree.dir.clone(), ours: false };
                        let m = oldmerge::merge(&tree, &three, &rules, false, None)?;
                        (m.tree, m.clean, m.places.into_keys().collect())
                    } else {
                        let ask =
                            ["merge-tree", "--write-tree", "-z", "--name-only", "--no-messages", &tip.commit, new];
                        let out = tree.run().args(ask).run()?;
                        if out.code != 0 && out.code != 1 {
                            return Err(run::failed(" merge-tree", &out));
                        }
                        let mut names = run::split(&out.out);
                        let merged = names.remove(0);
                        (merged, out.code == 0, names)
                    };
                    if !clean {
                        let both = format!("Your commits on {branch} and {from}");
                        if names.is_empty() {
                            // The file of the other side isn't in their folder, so they can't move it.
                            return Err(moved(&both, "Bring both together with Git itself, or ask an agent to."));
                        }
                        let real = |n: String| {
                            let cut = |c: &str| n.strip_suffix(c)?.strip_suffix('~').map(String::from);
                            cut(&tip.commit).or_else(|| cut(new)).unwrap_or(n.clone())
                        };
                        let mut names: Vec<String> = names.into_iter().map(real).collect();
                        names.dedup();
                        let text = format!("{both} changed the same lines or files");
                        return Err(named(ProblemKind::MergeConflict, &text, names));
                    }
                    let save = ["commit-tree", &merged, "-p", &tip.commit, "-p", new, "-F", "-"];
                    let save = who(&settings)?.into_iter().fold(tree.run().args(save), |r, (n, v)| r.env(n, v));
                    (save.input(format!("Merge {from} into {branch}")).text()?, merged)
                }
            };
            files = self.bring_in(project, &branch, &tree, &tip.commit, &merged, &commit, &hold)? as u32;
        }
        // As after a fetch of the user. It's only what they know of GitHub, so it isn't bad when it doesn't work.
        point(&mirror, KNOWN, new)?;
        let name = format!("+{KNOWN}:refs/remotes/{from}");
        let _ = crate::between(self.git.user(&top), &mirror, &[], &name).hold(&hold).run();
        Ok(Brought { commits, files, from })
    }
}

const NEW: &str = "refs/savrion/new";
const KNOWN: &str = "refs/savrion/known";
