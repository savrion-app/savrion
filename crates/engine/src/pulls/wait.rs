//! Merges on GitHub that the user clicked and that didn't happen yet: 10 seconds with Undo, or until CI passes. Each is
//! about one commit that goes into one branch. Anything else ends it.

use super::{Known, Pulls, of_kind, tell_task};
use crate::engine::{Engine, blocking};
use crate::hub::lock;
use crate::{problem, time};
use github::Ready;
use protocol::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

const UNDO: Duration = Duration::from_secs(10);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Wait {
    id: Id,
    head: String,
    way: MergeWay,
    /// None: it waits for CI.
    until: Option<Time>,
    started: bool,
    #[serde(default)]
    into: String,
    /// What it waits for, or why it isn't sure.
    #[serde(default)]
    says: Option<String>,
    /// It was ready at the last look, with this many checks.
    #[serde(skip)]
    ready: Option<usize>,
}

impl Wait {
    pub fn shown(&self) -> PullMerge {
        PullMerge {
            head: self.head.clone(),
            way: self.way,
            until: self.until.clone(),
            started: self.started,
            says: self.says.clone(),
        }
    }
}

/// Only what waits for CI goes on after a restart. Nobody sees the 10 seconds anymore.
pub fn after_restart(k: &mut Known) {
    for (n, w) in std::mem::take(&mut k.waits) {
        if w.started {
            let text =
                "Savrion closed while it merged this. Look if it's merged before you try again.";
            k.stopped.insert(n, text.into());
        } else if w.until.is_none() {
            k.waits.insert(n, w);
        }
    }
    let k2 = k.clone();
    k.shown.pulls.iter_mut().for_each(|p| k2.dress(p));
}

/// Our words when a merge of `w` can't go on with the pull request as it is now.
fn stops(w: &Wait, p: &Pull) -> Option<String> {
    if p.head != w.head {
        return Some("There are new commits, so it isn't merged. Read them first.".into());
    }
    if p.into != w.into {
        return Some(format!(
            "It goes into {} now and not into {}, so it isn't merged.",
            p.into, w.into
        ));
    }
    if p.state == PullState::Closed {
        return Some("It was closed on GitHub, so it isn't merged.".into());
    }
    if p.fits == Fits::Clash {
        return Some(format!(
            "It doesn't fit on {} anymore, so it isn't merged.",
            p.into
        ));
    }
    let failed =
        p.ci.iter()
            .find(|c| c.state == CiState::Failed)
            .filter(|_| w.until.is_none())?;
    Some(format!("“{}” failed, so it isn't merged.", failed.name))
}

pub fn judge_one(k: &mut Known, p: &Pull) {
    let Some(w) = k.waits.get(&p.number).filter(|w| !w.started) else {
        return;
    };
    if p.state == PullState::Merged {
        k.waits.remove(&p.number);
    } else if let Some(text) = stops(w, p) {
        k.waits.remove(&p.number);
        k.stopped.insert(p.number, text);
    }
}

pub fn judge_list(k: &mut Known) {
    for p in k.shown.pulls.clone() {
        judge_one(k, &p);
    }
}

/// Looks at CI for the merges that wait for it. Without a window nobody sees what happens, so then they wait on. They're
/// kept on the disk, also when the engine ends.
pub async fn run(e: Arc<Engine>) {
    let look = Duration::from_millis(if e.fake { 250 } else { 30_000 });
    loop {
        tokio::time::sleep(look).await;
        if !e.hub.watched() {
            continue;
        }
        for (project, number, id) in e.pulls.for_ci() {
            let e = e.clone();
            let _ = blocking(move || {
                e.pulls.look(&e, &project, number, &id);
                Ok(())
            })
            .await;
        }
    }
}

impl Pulls {
    fn for_ci(&self) -> Vec<(Id, u32, Id)> {
        let mut found = vec![];
        for (project, k) in lock(&self.all).iter() {
            let ci = k
                .waits
                .iter()
                .filter(|(_, w)| w.until.is_none() && !w.started);
            found.extend(ci.map(|(n, w)| (project.clone(), *n, w.id.clone())));
        }
        found
    }

    /// Merges when it's sure that CI passed, and else keeps in words why not.
    fn look(&self, e: &Arc<Engine>, project: &Id, number: u32, id: &Id) {
        let ready = self
            .page(e, project, number, GitHubAge::Looked)
            .and_then(|_| {
                // That look can have ended it.
                let wait = lock(&self.all)
                    .get(project)
                    .and_then(|k| k.waits.get(&number).filter(|w| w.id == *id).cloned());
                let Some(w) = wait else { return Ok(None) };
                let repo = self.same_place(e, project)?;
                self.hub.ready(&repo, number, &w.head, &w.into).map(Some)
            });
        let sure = self.change(e, project, |k| {
            let w = k
                .waits
                .get_mut(&number)
                .filter(|w| w.id == *id && !w.started)?;
            let before = w.ready.take();
            let stop = match ready {
                Ok(None) => return None,
                // A job that another one starts can come a moment later, so it has to be the same twice.
                Ok(Some(Ready::Yes(n))) if before == Some(n) => return Some(()),
                Ok(Some(Ready::Yes(n))) => {
                    w.ready = Some(n);
                    w.says = Some(
                        "CI passed. Savrion looks once more, because GitHub can add a check late."
                            .into(),
                    );
                    return None;
                }
                Ok(Some(Ready::No(text))) => text,
                Err(p) if p.kind == ProblemKind::GithubNoRights => {
                    format!("{} So it isn't merged.", p.text)
                }
                Ok(Some(Ready::Wait(text))) => {
                    w.says = Some(text);
                    return None;
                }
                Err(p) => {
                    w.says = Some(p.text);
                    return None;
                }
            };
            k.waits.remove(&number);
            k.stopped.insert(number, stop);
            None
        });
        if sure.flatten().is_some() {
            self.merge_now(e, project, number, id);
        }
    }

    pub fn merge(&self, e: &Arc<Engine>, call: Call) -> Result<Reply, Problem> {
        let Call::GithubMerge {
            project,
            repo,
            number,
            head,
            into,
            way,
            when_passed,
        } = call
        else {
            return Err(problem("This isn't a merge.", None));
        };
        self.same(e, &project, &repo)?;
        // As it is right now, not as the window saw it.
        let p = self.page(e, &project, number, GitHubAge::Looked)?.pull;
        if p.head != head {
            let text = "There are newer commits than the ones you looked at. Read those first.";
            return Err(of_kind(ProblemKind::GithubMoved, text));
        }
        if p.into != into {
            let text = format!("It goes into {} now. Look at it again first.", p.into);
            return Err(of_kind(ProblemKind::GithubMoved, &text));
        }
        let no = |text: &str| Err(problem(text, None));
        match p.state {
            PullState::Open => {}
            PullState::Draft => return no("This is still a draft. Mark it as ready first."),
            PullState::Merged => return no("This is merged already."),
            PullState::Closed => return no("This pull request is closed."),
        }
        let unread: Vec<String> = p
            .matter
            .iter()
            .filter(|f| !p.read.contains(f))
            .cloned()
            .collect();
        if !unread.is_empty() {
            let text = "Read the files that matter first.";
            return Err(problem(text, Some(unread.join("\n"))));
        }
        if p.fits == Fits::Clash {
            return no(&format!(
                "It doesn't fit on {} anymore. That has to be solved first.",
                p.into
            ));
        }
        if when_passed && p.ci.is_empty() {
            return no("There is no CI to wait for.");
        }
        let id = time::new_id();
        let until = (!when_passed).then(|| time::after(UNDO.as_millis() as u64));
        let wait = Wait {
            id: id.clone(),
            head,
            way,
            until,
            started: false,
            into,
            says: None,
            ready: None,
        };
        if let Some(text) = stops(&wait, &p) {
            return no(&text);
        }
        let begun = self.change(e, &project, |k| {
            // The window can be gone by now, and then nobody could press Undo.
            if k.waits.contains_key(&number) || !e.hub.watched() {
                return false;
            }
            k.stopped.remove(&number);
            k.waits.insert(number, wait);
            true
        });
        if begun != Some(true) {
            return no("This is being merged already.");
        }
        if !when_passed {
            let e = e.clone();
            tokio::runtime::Handle::current().spawn(async move {
                tokio::time::sleep(UNDO).await;
                let _ = blocking(move || {
                    e.pulls.merge_now(&e, &project, number, &id);
                    Ok(())
                })
                .await;
            });
        }
        Ok(Reply::Done)
    }

    pub fn undo(&self, e: &Engine, project: &Id, number: u32) -> Result<Reply, Problem> {
        let gone = self.change(e, project, |k| match k.waits.get(&number) {
            Some(w) if !w.started => k.waits.remove(&number).is_some(),
            _ => false,
        });
        match gone {
            Some(true) => Ok(Reply::Done),
            _ => Err(problem("It's too late for Undo.", None)),
        }
    }

    /// Nobody can press Undo anymore. What waits for CI stays, and waits until there is a window again.
    pub fn nobody_sees(&self, e: &Engine) {
        let projects: Vec<Id> = lock(&self.all).keys().cloned().collect();
        for id in projects {
            self.change(e, &id, |k| {
                k.waits.retain(|_, w| w.started || w.until.is_none())
            });
        }
    }

    fn merge_now(&self, e: &Arc<Engine>, project: &Id, number: u32, id: &Id) {
        let begun = self.change(e, project, |k| {
            let w = k
                .waits
                .get_mut(&number)
                .filter(|w| w.id == *id && !w.started)?;
            // The last window can have gone just now. `nobody_sees` ends a countdown, and CI is looked at again later.
            if !e.hub.watched() {
                return None;
            }
            w.started = true;
            let w = w.clone();
            // After a crash nobody would know that this was going on, so without the disk it doesn't begin.
            match self.write(k) {
                Ok(()) => Some(w),
                Err(p) => {
                    k.waits.remove(&number);
                    k.stopped.insert(number, p.text);
                    None
                }
            }
        });
        let Some(w) = begun.flatten() else { return };
        let done = self
            .same_place(e, project)
            .and_then(|repo| self.hub.merge(&repo, number, &w.head, &w.into, w.way));
        let merged = self.change(e, project, |k| {
            k.waits.remove(&number);
            k.whole = None;
            k.pages.remove(&number);
            if let Err(p) = &done {
                k.stopped.insert(number, p.text.clone());
                return None;
            }
            let i = k.shown.pulls.iter().position(|p| p.number == number)?;
            let mut pull = k.shown.pulls.remove(i);
            (pull.state, pull.merged, pull.merged_by) =
                (PullState::Merged, Some(time::now()), k.shown.me.clone());
            (pull.merging, pull.stopped) = (None, None);
            k.shown.merged.insert(0, pull.clone());
            Some(pull)
        });
        match (merged.flatten(), &done) {
            (Some(mut pull), Ok(commit)) => {
                // The task shows the commit that is on the branch now.
                pull.head = commit.clone();
                tell_task(e, project, pull);
            }
            // It may be merged after all. The page says it, and then the task hears it too.
            _ => drop(self.page(e, project, number, GitHubAge::Again)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_for_one_commit_and_one_branch() {
        let p = crate::pulls::quote::a_pull();
        let w = Wait {
            id: "w".into(),
            head: p.head.clone(),
            way: MergeWay::Squash,
            until: None,
            started: false,
            into: "main".into(),
            says: None,
            ready: None,
        };
        assert_eq!(stops(&w, &p), None);
        assert!(
            stops(
                &w,
                &Pull {
                    head: "f".repeat(40),
                    ..p.clone()
                }
            )
            .unwrap()
            .contains("new commits")
        );
        assert!(
            stops(
                &w,
                &Pull {
                    into: "staging".into(),
                    ..p.clone()
                }
            )
            .unwrap()
            .contains("staging")
        );
        // One that an older Savrion kept doesn't know its branch, so it ends.
        assert!(
            stops(
                &Wait {
                    into: String::new(),
                    ..w
                },
                &p
            )
            .is_some()
        );
    }
}
