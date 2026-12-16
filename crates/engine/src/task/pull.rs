//! The pull request of a task: a commit and a push of what the user saw, only on their click. Like a merge, it only
//! happens while no agent is there, and nothing that came later goes along.

use super::*;
use crate::ground::Ground;
use git::{Push, Pushed};
use github::NewPull;

/// What a push came to.
pub enum Sent {
    Done(Box<TaskGitHub>, String),
    /// Nothing was pushed.
    Theirs(Theirs),
    /// The branch is there, but the pull request isn't.
    Half(Box<TaskGitHub>, Problem),
}

impl Worker {
    /// `task.pull` and `task.push`.
    pub(super) fn send_up(&mut self, call: Call, to: Asker) {
        if let Some(p) = self.unsolved() {
            return to.reply(Err(p));
        }
        let project = match self.can_push() {
            Ok(project) => project,
            Err(p) => return to.reply(Err(p)),
        };
        self.close();
        let (e, task, from) = (self.e.clone(), self.task.clone(), self.extra.start.clone());
        let work = move || match call {
            Call::TaskPull { .. } => pull(&e, &project, &task, &from, call),
            _ => push(&e, &project, &task, &from, call),
        };
        self.work_alone(work, move |r| Done::Sent(to, r));
    }

    pub(super) fn can_push(&self) -> Result<Project, Problem> {
        if self.task.works == WorksIn::Alone {
            return Err(problem(
                "This chat has no project. Give it one first.",
                None,
            ));
        }
        if self.task.state == TaskState::Merging || self.merge.is_some() || self.checking {
            return Err(problem(
                "This task is being merged. Press Undo first, or wait until it's done.",
                None,
            ));
        }
        if self.checker.is_some() {
            return Err(problem(
                "The checks still run. Wait until they're done, or stop them.",
                None,
            ));
        }
        if self.turn
            || !self.sent.is_empty()
            || busy(self.task.state)
            || self.task.queue.iter().any(|q| self.can_go(q))
        {
            return Err(working());
        }
        if self.extra.start.is_empty() {
            return Err(problem("This task has no files yet.", None));
        }
        self.e.hub.project(&self.task.project).ok_or_else(gone)
    }

    pub(super) fn sent_up(&mut self, to: Asker, sent: Result<Sent, Problem>) {
        let reply = match sent {
            Err(p) => Err(p),
            Ok(Sent::Theirs(theirs)) => {
                let on = self.task.github.as_ref();
                let branch = on.and_then(|g| g.branch.clone()).unwrap_or_default();
                self.clashes_there(&branch, &theirs);
                Ok(Reply::Theirs { theirs })
            }
            Ok(Sent::Half(on, p)) => {
                self.task.github = Some(*on);
                self.publish().and(Err(p))
            }
            Ok(Sent::Done(on, text)) => {
                self.task.github = Some(*on);
                self.solve_over();
                self.add(None, Body::Note { text });
                self.publish().map(|()| Reply::Task {
                    task: self.task.clone(),
                })
            }
        };
        to.reply(reply);
    }

    /// The pull request was merged on GitHub, by us or by someone else. The user's own folder has it once they pull.
    pub(super) fn merged_there(&mut self, pull: &Pull) -> Result<Reply, Problem> {
        let Some(on) = self
            .task
            .github
            .as_mut()
            .filter(|g| g.pull == Some(pull.number) && !g.merged)
        else {
            return Ok(Reply::Done);
        };
        on.merged = true;
        let done = Body::MergeDone {
            commit: pull.head.clone(),
            into: pull.into.clone(),
            lines: pull.lines,
        };
        self.add(None, done);
        self.end_programs();
        if matches!(
            self.task.state,
            TaskState::Ready | TaskState::Answered | TaskState::Done
        ) && !self.turn
            && self.job.is_none()
        {
            self.state(TaskState::Merged, None);
        } else {
            self.publish()?;
        }
        Ok(Reply::Done)
    }

    /// A merge into the user's folder would put the same work on the branch twice.
    pub(super) fn has_pull(&self) -> Option<Problem> {
        let on = self.task.github.as_ref().filter(|g| !g.merged)?;
        let n = on.pull?;
        Some(problem(
            &format!("This task has pull request #{n}. Merge that one, or close it first."),
            None,
        ))
    }
}

impl Engine {
    /// From the copy of the task, or from the user's folder: then only what this task changed there.
    fn push(&self, project: &Project, task: &Task, how: &Push) -> Result<Pushed, Problem> {
        let extra = lock(&self.extras).get(&task.id).cloned().ok_or_else(gone)?;
        match Ground::of(task, &extra) {
            Ground::Copy => self.git.push(project, &task.id, how),
            Ground::Desk(desk) => self.git.desk_push(&desk, project, &task.id, how),
        }
    }
}

/// Where the task begins: at the newest commit of a pull request, or on the user's branch.
pub fn copy(e: &Engine, project: &Project, task: &Task) -> Result<git::Copy, Problem> {
    let on = task.github.as_ref();
    let pull = on.and_then(|g| {
        Some((
            g,
            g.pull?,
            g.head.as_ref()?,
            g.branch.as_ref()?,
            g.branch_repo.as_ref()?,
        ))
    });
    let Some((on, number, commit, branch, from)) = pull else {
        return e.git.copy(project, &task.id);
    };
    let place = e.pulls.place(e, project)?;
    let of = git::Branch {
        net: &e.pulls.net(),
        url: &url_of(&place, &on.repo),
        name: &format!("refs/pull/{number}/head"),
        commit,
        push_url: &url_of(&place, from),
        branch,
    };
    e.git.copy_of(project, &task.id, &of)
}

/// Puts the work of the task together with what it has to go into, in its copy. With the name of that branch.
pub fn fit(
    e: &std::sync::Arc<Engine>,
    project: &Project,
    task: &Task,
    from: &str,
) -> Result<(git::Fitted, String), Problem> {
    let solve = task.solve.as_ref().ok_or_else(gone)?;
    if !solve.github {
        let fitted = e.git.solve(project, &task.id, from, &git::Onto::Base)?;
        return Ok((fitted, solve.into.clone()));
    }
    let none = || problem("This task has no branch on GitHub yet.", None);
    let on = task.github.as_ref().ok_or_else(none)?;
    let both = on.branch.as_ref().zip(on.branch_repo.as_ref());
    let (branch, of) = both.ok_or_else(none)?;
    let place = e.pulls.place(e, project)?;
    known(&place, task, of)?;
    let (net, url) = (&e.pulls.net(), &url_of(&place, of));
    // Someone else pushed to it.
    if solve.into == *branch {
        let onto = git::Onto::Theirs { net, url, branch };
        let fitted = e.git.solve(project, &task.id, from, &onto)?;
        return Ok((fitted, branch.clone()));
    }
    let number = on.pull.ok_or_else(none)?;
    let page = e.pulls.page(e, &project.id, number, GitHubAge::Looked)?;
    let into = page.pull.into;
    let onto = git::Onto::Into {
        net,
        url,
        branch,
        into_url: &url_of(&place, &on.repo),
        into: &into,
    };
    Ok((e.git.solve(project, &task.id, from, &onto)?, into))
}

/// As the user's own Git has it, so its own sign-in works. A fork of someone else isn't in there.
fn url_of(place: &crate::pulls::Place, repo: &str) -> String {
    match repo {
        r if is(r, &place.push, &place.push_from) => place.push_url.clone(),
        r if is(r, &place.repo, &place.from) => place.url.clone(),
        r => format!("https://github.com/{r}"),
    }
}

/// A task that began before the repository got a new name on GitHub still has the old one.
fn is(repo: &str, now: &github::Repo, before: &str) -> bool {
    repo.eq_ignore_ascii_case(now.name()) || repo.eq_ignore_ascii_case(before)
}

/// Only a repository that the window could have shown for this task.
fn known(place: &crate::pulls::Place, task: &Task, repo: &str) -> Result<(), Problem> {
    let own = task.github.as_ref().and_then(|g| g.branch_repo.as_deref());
    let ours = is(repo, &place.push, &place.push_from) || is(repo, &place.repo, &place.from);
    if ours || own.is_some_and(|r| r.eq_ignore_ascii_case(repo)) {
        return Ok(());
    }
    let text = "This project belongs to another repository now. Look again before you push.";
    Err(Problem {
        kind: ProblemKind::GithubMoved,
        text: text.into(),
        detail: None,
    })
}

fn pull(
    e: &Engine,
    project: &Project,
    task: &Task,
    from: &str,
    call: Call,
) -> Result<Sent, Problem> {
    let Call::TaskPull {
        seen,
        repo,
        branch_repo,
        branch,
        into,
        title,
        text,
        message,
        leave,
        reviewers,
        draft,
        ..
    } = call
    else {
        return Err(problem("This isn't a pull request.", None));
    };
    let now = task.github.as_ref().filter(|g| !g.merged);
    if let Some(n) = now.and_then(|g| g.pull) {
        return Err(problem(
            &format!("This task already has pull request #{n}."),
            None,
        ));
    }
    let place = e.pulls.place(e, project)?;
    known(&place, task, &repo)?;
    known(&place, task, &branch_repo)?;
    // It can have a new name on GitHub since the window read it. That's still the repository on the button.
    let there = e
        .pulls
        .hub
        .now(&github::Repo::named(&repo).ok_or_else(gone)?);
    let mut on = TaskGitHub {
        repo: repo.clone(),
        issue: task
            .github
            .as_ref()
            .and_then(|g| g.issue)
            .filter(|_| now.is_some()),
        pull: None,
        url: None,
        branch: Some(branch.clone()),
        branch_repo: Some(branch_repo.clone()),
        head: None,
        pushed: None,
        state: None,
        theirs: false,
        merged: false,
    };
    // An earlier try pushed it, and then GitHub or the internet was gone.
    let before =
        now.filter(|g| g.branch.as_ref() == Some(&branch) && g.state.as_ref() == Some(&seen));
    let half = before.is_some_and(|g| g.head.is_some());
    let mut arrived = false;
    if half {
        let g = before.cloned().unwrap_or_else(|| on.clone());
        (on.head, on.pushed, on.state) = (g.head, g.pushed, g.state);
    } else {
        let net = e.pulls.net();
        let how = Push {
            net: &net,
            from,
            seen: &seen,
            url: &url_of(&place, &branch_repo),
            into_url: &url_of(&place, &repo),
            into: &into,
            branch: &branch,
            message: &message,
            leave: &leave,
            after: None,
            first: true,
        };
        match e.push(project, task, &how)? {
            Pushed::Theirs(theirs) => return Ok(Sent::Theirs(theirs)),
            Pushed::Done { commit, new } => {
                arrived = !new;
                (on.head, on.pushed, on.state) = (Some(commit), Some(time::now()), Some(seen));
            }
        }
    }
    let owner = branch_repo.split('/').next().unwrap_or_default();
    let head = match branch_repo.eq_ignore_ascii_case(&repo) {
        true => branch.clone(),
        false => format!("{owner}:{branch}"),
    };
    let new = NewPull {
        head: &head,
        into: &into,
        title: &title,
        text: &text,
        draft,
    };
    let hub = &e.pulls.hub;
    // The same when its push arrived, but the engine never heard that.
    let made = match half || arrived {
        true => hub
            .open_of(&there, owner, &branch)
            .and_then(|had| had.map_or_else(|| hub.open(&there, &new), Ok)),
        false => hub.open(&there, &new),
    };
    // GitHub can have made it, and then the answer got lost.
    let made = made.or_else(|p| match p.kind {
        ProblemKind::Offline => hub.open_of(&there, owner, &branch).ok().flatten().ok_or(p),
        _ => Err(p),
    });
    let (number, url) = match made {
        Ok(made) => made,
        Err(mut p) => {
            p.text = format!(
                "Your branch is on GitHub, but the pull request isn't there yet. {}",
                p.text
            );
            return Ok(Sent::Half(Box::new(on), p));
        }
    };
    (on.pull, on.url) = (Some(number), Some(url));
    let mut words = format!("Opened pull request #{number} in {repo}.");
    if !reviewers.is_empty() {
        let names = reviewers.join(", ");
        let asked = hub.post(
            &there,
            &Post::AskReview {
                number,
                people: reviewers,
            },
        );
        words += &match asked {
            Ok(_) => format!(" Asked {names} to review it."),
            Err(p) => format!(" Nobody was asked to review it: {}", p.text),
        };
    }
    Ok(Sent::Done(Box::new(on), words))
}

fn push(
    e: &Engine,
    project: &Project,
    task: &Task,
    from: &str,
    call: Call,
) -> Result<Sent, Problem> {
    let Call::TaskPush {
        seen,
        branch_repo,
        branch,
        message,
        leave,
        after,
        ..
    } = call
    else {
        return Err(problem("This isn't a push.", None));
    };
    let Some(on) = task
        .github
        .as_ref()
        .filter(|g| !g.merged && g.branch.is_some())
    else {
        return Err(problem("This task has no branch on GitHub yet.", None));
    };
    if on.branch.as_ref() != Some(&branch) || on.branch_repo.as_ref() != Some(&branch_repo) {
        let text = "This task is on another branch now. Look again before you push.";
        return Err(Problem {
            kind: ProblemKind::GithubMoved,
            text: text.into(),
            detail: None,
        });
    }
    let place = e.pulls.place(e, project)?;
    known(&place, task, &branch_repo)?;
    let net = e.pulls.net();
    let how = Push {
        net: &net,
        from,
        seen: &seen,
        url: &url_of(&place, &branch_repo),
        into_url: &url_of(&place, &on.repo),
        into: project.base.as_deref().unwrap_or("main"),
        branch: &branch,
        message: &message,
        leave: &leave,
        after: after.as_deref(),
        first: false,
    };
    match e.push(project, task, &how)? {
        Pushed::Theirs(theirs) => Ok(Sent::Theirs(theirs)),
        Pushed::Done { commit, .. } => {
            let mut on = on.clone();
            (on.head, on.pushed, on.state) = (Some(commit), Some(time::now()), Some(seen));
            Ok(Sent::Done(
                Box::new(on),
                format!("Pushed to {branch} in {branch_repo}."),
            ))
        }
    }
}
