//! Pull requests, issues and CI of the projects: what we know of them, and what the user posts.
//!
//! GitHub is only asked for what a window shows, and for a merge that waits for CI. What we know stays in
//! `github/<project>.json`, so it's there at once and also without internet. Everything that changes something on GitHub
//! begins at a call of a window. An agent has no way to make such a call.

mod draft;
pub use draft::commit_message;
mod quote;
mod wait;

pub use wait::run;

use crate::engine::{Engine, disk, nobody};
use crate::hub::lock;
use crate::{files, once, problem, time};
use github::{Gh, Github, Repo, SignIn};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wait::Wait;

/// The list of GitHub doesn't count CI, a review or a branch that moved as a change. So it's read whole after this.
const OLD: Duration = Duration::from_secs(300);

pub struct Pulls {
    pub hub: Github,
    gh: Gh,
    fake: bool,
    dir: PathBuf,
    all: Mutex<HashMap<Id, Known>>,
    /// One question at a time for each project, so two windows don't ask the same twice.
    turns: Mutex<HashMap<Id, Arc<Mutex<()>>>>,
    /// What is being posted now. A second click on the same thing is refused.
    posting: Mutex<Vec<(Id, Post)>>,
    signing: Mutex<Option<SignIn>>,
    /// Bind generated quote files to the context in which this engine showed them.
    quotes: Mutex<HashMap<String, quote::Receipt>>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Known {
    shown: GitHub,
    /// `owner/name` as the user's own Git has it. Another one: nothing here counts anymore.
    from: String,
    /// The files that the user read, for the commit they were at.
    read: BTreeMap<u32, (String, Vec<String>)>,
    waits: BTreeMap<u32, Wait>,
    stopped: BTreeMap<u32, String>,
    #[serde(skip)]
    pages: HashMap<u32, PullPage>,
    /// When the list was last read whole.
    #[serde(skip)]
    whole: Option<Instant>,
}

/// Where pull requests of a project are, and where its branches go.
pub struct Place {
    /// Its name on GitHub now. After a new name there, the remote of the user still has the old one. Git finds its way with
    /// that, and reading too, but what is posted at the old name doesn't arrive.
    pub repo: Repo,
    /// As the user's own Git has it.
    pub from: String,
    pub url: String,
    pub push: Repo,
    pub push_from: String,
    pub push_url: String,
}

fn gone() -> Problem {
    problem("This project is gone.", None)
}

fn of_kind(kind: ProblemKind, text: &str) -> Problem {
    Problem {
        kind,
        text: text.into(),
        detail: None,
    }
}

impl Known {
    fn new(project: &Id, from: &str) -> Known {
        let shown = GitHub {
            project: project.clone(),
            repo: None,
            url: None,
            me: None,
            can_write: false,
            ways: vec![],
            pulls: vec![],
            merged: vec![],
            issues: vec![],
            more_issues: false,
            pulls_at: None,
            issues_at: None,
            problem: None,
            wait_until: None,
        };
        let from = from.to_string();
        let (read, waits, stopped) = Default::default();
        Known {
            shown,
            from,
            read,
            waits,
            stopped,
            pages: HashMap::new(),
            whole: None,
        }
    }

    /// With what only we know of it.
    fn dress(&self, pull: &mut Pull) {
        pull.read = match self.read.get(&pull.number) {
            Some((head, files)) if *head == pull.head => files.clone(),
            _ => vec![],
        };
        pull.merging = self.waits.get(&pull.number).map(Wait::shown);
        pull.stopped = self.stopped.get(&pull.number).cloned();
    }

    fn repository(&self) -> &str {
        self.shown.repo.as_deref().unwrap_or(&self.from)
    }

    fn matches_source(&self, from: &str, repo: &str) -> bool {
        self.from == from && self.repository().eq_ignore_ascii_case(repo)
    }

    fn accept_page(&mut self, from: &str, repo: &str, page: PullPage) -> Option<PullPage> {
        if !self.matches_source(from, repo) {
            return None;
        }
        let page = self.learn(page);
        wait::judge_one(self, &page.pull);
        Some(self.learn(page))
    }

    /// A newer look at one pull request, also for the list.
    fn learn(&mut self, mut page: PullPage) -> PullPage {
        self.dress(&mut page.pull);
        let n = page.pull.number;
        let open = matches!(page.pull.state, PullState::Open | PullState::Draft);
        match self.shown.pulls.iter().position(|p| p.number == n) {
            Some(i) if open => self.shown.pulls[i] = page.pull.clone(),
            Some(i) => {
                let pull = self.shown.pulls.remove(i);
                if page.pull.state == PullState::Merged {
                    self.shown.merged.retain(|p| p.number != n);
                    self.shown.merged.insert(
                        0,
                        Pull {
                            merged: page.pull.merged.clone(),
                            ..pull
                        },
                    );
                }
            }
            None => {}
        }
        self.pages.insert(n, page.clone());
        page
    }
}

impl Pulls {
    pub fn open(data: &Path, fake: bool) -> Pulls {
        let dir = data.join("github");
        // With --fake the user's real `gh` is never started, also not when the pretend one is missing.
        let gh = match (fake, std::env::var_os("SAVRION_GH")) {
            (false, _) => Gh::new(data),
            (true, exe) => Gh::only(exe.map(PathBuf::from), data),
        };
        let mut all = HashMap::new();
        for file in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let read = std::fs::read(file.path()).ok();
            if let Some(mut known) = read.and_then(|b| serde_json::from_slice::<Known>(&b).ok()) {
                wait::after_restart(&mut known);
                all.insert(known.shown.project.clone(), known);
            }
        }
        Pulls {
            hub: Github::new(Box::new(gh.clone())),
            gh,
            fake,
            dir,
            all: Mutex::new(all),
            turns: Mutex::default(),
            posting: Mutex::default(),
            signing: Mutex::default(),
            quotes: Mutex::default(),
        }
    }

    /// How Git reaches GitHub: with the user's own sign-in, and else the one of `gh`.
    pub fn net(&self) -> git::Net {
        git::Net {
            gh: self.gh.find().filter(|_| !self.fake),
            files: self.fake,
        }
    }

    /// Where the pull requests of this project are. An error when it isn't on GitHub.
    pub fn place(&self, e: &Engine, project: &Project) -> Result<Place, Problem> {
        let remotes = e.git.remotes(project)?;
        let on: Vec<(&str, Repo, &str)> = remotes
            .iter()
            .filter_map(|(name, url)| Some((name.as_str(), Repo::of(url)?, url.as_str())))
            .collect();
        let none = || of_kind(ProblemKind::GithubNone, "This project isn't on GitHub.");
        let (_, repo, url) = on.first().cloned().ok_or_else(none)?;
        let (_, push, push_url) =
            on.iter()
                .find(|r| r.0 == "origin")
                .cloned()
                .unwrap_or(("", repo.clone(), url));
        let (from, push_from) = (repo.name().to_string(), push.name().to_string());
        let name = lock(&self.all)
            .get(&project.id)
            .filter(|k| k.from == from)
            .and_then(|k| Repo::named(k.shown.repo.as_deref()?));
        let repo = name.unwrap_or(repo);
        let push = if push_from == from {
            repo.clone()
        } else {
            push
        };
        Ok(Place {
            repo,
            from,
            url: url.into(),
            push,
            push_from,
            push_url: push_url.into(),
        })
    }

    /// The project with the repository that the window showed. Another one by now: nothing happens there.
    fn same(&self, e: &Engine, id: &Id, repo: &str) -> Result<(Project, Repo), Problem> {
        let project = e.hub.project(id).ok_or_else(gone)?;
        let place = self.place(e, &project)?;
        let here = place.from.as_str();
        // GitHub can write the name in another way, or have a new one for it. Both have to be about the same remote.
        let known = lock(&self.all)
            .get(id)
            .map(|k| (k.from.clone(), k.shown.repo.clone()));
        let (from, name) = known.unwrap_or_else(|| (here.into(), None));
        if from != here || !name.as_deref().unwrap_or(here).eq_ignore_ascii_case(repo) {
            let text =
                "This project belongs to another repository now. Look again before you post.";
            return Err(of_kind(ProblemKind::GithubMoved, text));
        }
        Ok((project, place.repo))
    }

    fn repo(&self, e: &Engine, id: &Id) -> Result<Repo, Problem> {
        Ok(self.here(e, id)?.repo)
    }

    fn here(&self, e: &Engine, id: &Id) -> Result<Place, Problem> {
        self.place(e, &e.hub.project(id).ok_or_else(gone)?)
    }

    /// The same, but an error when the project has another repository than what we know is about.
    fn same_place(&self, e: &Engine, id: &Id) -> Result<Repo, Problem> {
        let place = self.here(e, id)?;
        if lock(&self.all)
            .get(id)
            .is_some_and(|k| k.from == place.from)
        {
            return Ok(place.repo);
        }
        Err(of_kind(
            ProblemKind::GithubMoved,
            "This project belongs to another repository now.",
        ))
    }

    /// The project is gone, so nothing of it waits anymore.
    pub fn forget(&self, id: &Id) {
        lock(&self.quotes).retain(|_, receipt| &receipt.project != id);
        let mut all = lock(&self.all);
        all.remove(id);
        let _ = std::fs::remove_file(self.dir.join(format!("{id}.json")));
    }

    /// Changes what we know, keeps it and shows it, if it's different.
    fn change<T>(&self, e: &Engine, id: &Id, work: impl FnOnce(&mut Known) -> T) -> Option<T> {
        let mut all = lock(&self.all);
        let known = all.get_mut(id)?;
        let before = (known.shown.clone(), known.waits.clone());
        let done = work(known);
        let (mut pulls, shown) = (std::mem::take(&mut known.shown.pulls), known.clone());
        pulls.iter_mut().for_each(|p| shown.dress(p));
        known.shown.pulls = pulls;
        if (&before.0, &before.1) != (&known.shown, &known.waits) {
            self.save(known);
            e.hub.change(Change::GitHub {
                github: known.shown.clone(),
            });
        }
        Some(done)
    }

    /// Only what we'd ask again, so a full disk is no reason to stop.
    fn save(&self, known: &Known) {
        let _ = self.write(known);
    }

    fn write(&self, known: &Known) -> Result<(), Problem> {
        let file = self.dir.join(format!("{}.json", known.shown.project));
        computer::save(&file, &serde_json::to_vec(known).map_err(disk)?).map_err(disk)
    }

    // ---------- reading

    pub fn read(
        &self,
        e: &Arc<Engine>,
        id: &Id,
        what: GitHubWhat,
        age: GitHubAge,
        pages: u32,
    ) -> Result<GitHub, Problem> {
        let project = e.hub.project(id).ok_or_else(gone)?;
        if age == GitHubAge::Kept
            && let Some(known) = lock(&self.all).get(id)
        {
            return Ok(known.shown.clone());
        }
        let turn = lock(&self.turns).entry(id.clone()).or_default().clone();
        let _turn = lock(&turn);
        let place = self.place(e, &project);
        let from = match &place {
            Ok(p) => Some(p.from.clone()),
            Err(p) if p.kind == ProblemKind::GithubNone => Some(String::new()),
            // Git couldn't look just now. That says nothing about what we know.
            Err(_) => None,
        };
        {
            let mut all = lock(&self.all);
            if all
                .get(id)
                .is_none_or(|k| from.as_ref().is_some_and(|f| *f != k.from))
            {
                // Removed while this waited for its turn: it would come back in here and on the disk. `forget` comes after
                // the project is gone, and takes the same lock.
                e.hub.project(id).ok_or_else(gone)?;
                all.insert(
                    id.clone(),
                    Known::new(id, from.as_deref().unwrap_or_default()),
                );
            }
        }
        let asked = match place {
            Err(p) => Err(p),
            Ok(place) => {
                self.change(e, id, |k| {
                    if k.from != place.from {
                        return;
                    }
                    k.shown.repo.get_or_insert_with(|| place.repo.name().into());
                    k.shown.url.get_or_insert_with(|| place.repo.url());
                });
                match (age, what) {
                    (GitHubAge::Kept, _) => Ok(()),
                    (_, GitHubWhat::Pulls) => self.read_pulls(e, id, &place.from, &place.repo, age),
                    (_, GitHubWhat::Issues) => {
                        self.hub.issues(&place.repo, pages).map(|(issues, more)| {
                            self.change(e, id, |k| {
                                (k.shown.issues, k.shown.more_issues) = (issues, more);
                                k.shown.issues_at = Some(time::now());
                            });
                        })
                    }
                }
            }
        };
        self.change(e, id, |k| {
            k.shown.problem = asked.err();
            k.shown.wait_until = self
                .hub
                .waits()
                .map(|at| time::after(at.saturating_mul(1000).saturating_sub(ms())));
        });
        let known = lock(&self.all).get(id).map(|k| k.shown.clone());
        known.ok_or_else(gone)
    }

    fn read_pulls(
        &self,
        e: &Arc<Engine>,
        id: &Id,
        from: &str,
        repo: &Repo,
        age: GitHubAge,
    ) -> Result<(), Problem> {
        let moving = |p: &Pull| {
            p.fits == Fits::Unknown
                || p.ci
                    .iter()
                    .any(|c| matches!(c.state, CiState::Running | CiState::Waiting))
        };
        let again = lock(&self.all).get(id).is_none_or(|k| {
            age == GitHubAge::Again
                || k.whole.is_none_or(|at| at.elapsed() > OLD)
                || k.shown.pulls.iter().any(moving)
        });
        let lists = self.hub.pulls(repo, again)?;
        let learned = self.change(e, id, |k| {
            if !k.matches_source(from, repo.name()) {
                return None;
            }
            k.shown.pulls_at = Some(time::now());
            if let Some(l) = lists {
                k.whole = Some(Instant::now());
                (k.shown.me, k.shown.can_write, k.shown.ways) = (Some(l.me), l.can_write, l.ways);
                k.shown.url = Some(format!("https://github.com/{}", l.repo));
                k.shown.repo = Some(l.repo);
                (k.shown.pulls, k.shown.merged) = (l.pulls, l.merged);
                let open = |n: &u32| k.shown.pulls.iter().any(|p| p.number == *n);
                k.read.retain(|n, _| open(n));
                k.stopped.retain(|n, _| open(n));
                wait::judge_list(k);
            }
            Some((k.repository().to_owned(), k.shown.merged.clone()))
        });
        let Some(Some((name, merged))) = learned else {
            return Ok(());
        };
        merged
            .into_iter()
            .for_each(|p| tell_task(e, id, from, &name, p));
        Ok(())
    }

    pub fn page(
        &self,
        e: &Arc<Engine>,
        id: &Id,
        number: u32,
        age: GitHubAge,
    ) -> Result<PullPage, Problem> {
        let kept = || {
            lock(&self.all)
                .get(id)
                .and_then(|k| k.pages.get(&number).cloned())
        };
        if let (GitHubAge::Kept, Some(page)) = (age, kept()) {
            return Ok(page);
        }
        let Place { repo, from, .. } = self.here(e, id)?;
        {
            let mut all = lock(&self.all);
            if all.get(id).is_none_or(|k| k.from != from) {
                // As in `read`.
                e.hub.project(id).ok_or_else(gone)?;
                all.insert(id.clone(), Known::new(id, &from));
            }
        }
        let kept = kept();
        let page = self
            .hub
            .page(&repo, number, kept, age == GitHubAge::Again)?;
        let learned = self.change(e, id, |k| k.accept_page(&from, repo.name(), page));
        let page = learned.ok_or_else(gone)?.ok_or_else(|| {
            of_kind(
                ProblemKind::GithubMoved,
                "The repository changed. Open the pull request again.",
            )
        })?;
        if page.pull.state == PullState::Merged {
            tell_task(e, id, &from, repo.name(), page.pull.clone());
        }
        Ok(page)
    }

    pub fn seen(
        &self,
        e: &Engine,
        id: &Id,
        number: u32,
        head: String,
        file: String,
        read: bool,
    ) -> Reply {
        self.change(e, id, |k| {
            let seen = k.read.entry(number).or_default();
            if seen.0 != head {
                *seen = (head, vec![]);
            }
            seen.1.retain(|f| *f != file);
            if read {
                seen.1.push(file);
            }
            let kept = seen.1.clone();
            if let Some(page) = k.pages.get_mut(&number) {
                page.pull.read = kept;
            }
        });
        Reply::Done
    }

    /// The whole log of a check, without the values of the user's own secrets that it may have.
    pub fn log(&self, e: &Engine, id: &Id, check: &str) -> Result<Reply, Problem> {
        let text = self.hub.log(&self.repo(e, id)?, check)?;
        Ok(Reply::Text { text })
    }

    pub fn why(&self, e: &Engine, id: &Id, check: &str) -> Result<CiWhy, Problem> {
        self.hub.why(&self.repo(e, id)?, check)
    }

    pub fn issue(&self, e: &Engine, id: &Id, number: u32) -> Result<IssuePage, Problem> {
        self.hub.issue(&self.repo(e, id)?, number)
    }

    // ---------- what the user posts

    pub fn post(&self, e: &Arc<Engine>, id: &Id, repo: &str, post: Post) -> Result<Reply, Problem> {
        let (_, repo) = self.same(e, id, repo)?;
        let this = (id.clone(), post);
        {
            let mut posting = lock(&self.posting);
            if posting.contains(&this) {
                return Err(problem("This is being posted already.", None));
            }
            posting.push(this.clone());
        }
        let done = self.hub.post(&repo, &this.1);
        lock(&self.posting).retain(|p| *p != this);
        // The next look reads it whole, also when it isn't sure if this arrived.
        self.change(e, id, |k| {
            k.whole = None;
            match &this.1 {
                Post::Comment { number, .. }
                | Post::Answer { number, .. }
                | Post::Review { number, .. }
                | Post::Edit { number, .. }
                | Post::Ready { number }
                | Post::Close { number }
                | Post::Reopen { number }
                | Post::AskReview { number, .. }
                | Post::Rerun { number, .. } => drop(k.pages.remove(number)),
                Post::Issue { .. } => {}
            }
        });
        let (url, number) = done?;
        Ok(Reply::Posted { url, number })
    }

    // ---------- tasks

    /// What a task gets that is about this issue.
    pub fn on_issue(&self, repo: &Repo, number: u32) -> TaskGitHub {
        TaskGitHub {
            repo: repo.name().into(),
            issue: Some(number),
            pull: None,
            url: None,
            branch: None,
            branch_repo: None,
            head: None,
            pushed: None,
            state: None,
            theirs: false,
            merged: false,
        }
    }

    /// The same for a task on the branch of a pull request, with the branch it goes into. None: it isn't open anymore.
    pub fn on_pull(
        &self,
        e: &Arc<Engine>,
        project: &Id,
        repo: &Repo,
        number: u32,
    ) -> Result<Option<(TaskGitHub, String)>, Problem> {
        let page = self.page(e, project, number, GitHubAge::Looked)?.pull;
        if !matches!(page.state, PullState::Open | PullState::Draft) {
            return Ok(None);
        }
        let on = TaskGitHub {
            pull: Some(number),
            url: Some(page.url),
            issue: page.closes.first().copied(),
            branch: Some(page.branch),
            branch_repo: Some(page.fork.unwrap_or_else(|| repo.name().into())),
            head: Some(page.head),
            theirs: !page.mine,
            ..self.on_issue(repo, number)
        };
        Ok(Some((on, page.into)))
    }

    /// A new task on an issue or on the branch of a pull request.
    pub fn start(&self, e: &Arc<Engine>, call: Call) -> Result<Reply, Problem> {
        let Call::GithubTask {
            project,
            number,
            pull,
            title,
            quote,
            text,
            files,
            agent,
            model,
            effort,
            setting,
            after_plan,
            solve,
            send,
        } = call
        else {
            return Err(problem("This isn't a new task.", None));
        };
        let all: Vec<String> = quote.iter().chain(&files).cloned().collect();
        // First of all: what was quoted for it is used up.
        if let Some(task) = e.started_with(
            once::number(send.clone()).as_deref(),
            Some(once::words(&text, &all)),
        )? {
            return Ok(Reply::Task { task });
        }
        let p = e.hub.project(&project).ok_or_else(gone)?;
        let place = self.place(e, &p)?;
        let receipt = {
            let quotes = lock(&self.quotes);
            quote
                .as_ref()
                .map(|path| quotes.get(path).cloned().ok_or_else(quote::changed))
                .transpose()?
        };
        if files.iter().any(|f| files::is_github(&e.data, f)) {
            return Err(quote::changed());
        }
        if let Some(receipt) = &receipt {
            receipt.check(&project, &place, number, pull)?;
        }
        let (on, into) = match pull {
            false => (self.on_issue(&place.repo, number), None),
            true => {
                let found = self.on_pull(e, &project, &place.repo, number)?;
                let (on, into) =
                    found.ok_or_else(|| problem("This pull request isn't open anymore.", None))?;
                (on, solve.then(|| crate::task::solve::first(into)))
            }
        };
        if let (Some(receipt), Some(path)) = (&receipt, &quote) {
            receipt.verify(self, e, path, on.head.as_deref())?;
            // Atomically claim this preview after all slow checks. A second window cannot reuse it.
            lock(&self.quotes).remove(path).ok_or_else(quote::changed)?;
        }
        // A pull request needs a copy of its own.
        let works = Some(WorksIn::Copy);
        let start = Call::TaskStart {
            subagent_model: None,
            project,
            text,
            files: all,
            agent,
            model,
            effort,
            setting,
            works,
            after_plan,
            account: None,
            send,
            from: None,
        };
        let title = agents::one_line(&title);
        let own = (!title.is_empty()).then(|| (time::new_id(), title));
        let result = e.start_on(start, own, Some(on), into);
        if result.is_err()
            && let (Some(path), Some(receipt)) = (quote, receipt)
        {
            lock(&self.quotes).insert(path, receipt);
        }
        result
    }

    // ---------- the sign-in

    pub fn sign_in(&self, e: &Arc<Engine>) -> Result<Reply, Problem> {
        let keep = SignIn::default();
        if let Some(before) = lock(&self.signing).replace(keep.clone()) {
            before.stop();
        }
        if self.gh.find().is_none() {
            return Err(self.hub.me().err().unwrap_or_else(gone));
        }
        let (e, gh) = (e.clone(), self.gh.clone());
        // It can take minutes, and the engine may end in the meantime.
        std::thread::spawn(move || {
            let show = |code, url, done, problem| {
                e.hub.change(Change::GitHubSignIn {
                    code,
                    url,
                    done,
                    problem,
                });
            };
            let done = gh.sign_in(&keep, |code, url| show(Some(code), Some(url), false, None));
            if done.is_ok() {
                e.pulls.hub.forget();
                e.auto.ask_now();
                lock(&e.pulls.all).values_mut().for_each(|k| k.whole = None);
            }
            show(None, None, true, done.err());
        });
        Ok(Reply::Done)
    }

    pub fn stop_sign_in(&self) {
        if let Some(keep) = lock(&self.signing).take() {
            keep.stop();
        }
    }

    fn reviewed_viewer(
        &self,
        e: &Engine,
        id: &Id,
        from: &str,
        repo: &Repo,
        me: &str,
    ) -> Result<(), Problem> {
        if me.is_empty() || !self.hub.fresh_viewer()?.eq_ignore_ascii_case(me) {
            return Err(quote::changed());
        }
        let now = self.here(e, id)?;
        if now.from != from
            || &now.repo != repo
            || lock(&self.all).get(id).is_some_and(|known| {
                !known.matches_source(from, repo.name())
                    || known
                        .shown
                        .me
                        .as_deref()
                        .is_some_and(|v| !v.eq_ignore_ascii_case(me))
            })
        {
            return Err(quote::changed());
        }
        Ok(())
    }

    /// Writes a part of GitHub down for an agent.
    pub fn quote(&self, e: &Arc<Engine>, id: &Id, part: GitHubPart) -> Result<Reply, Problem> {
        let Place { repo, from, .. } = self.here(e, id)?;
        let me = self.hub.me()?;
        let number = match &part {
            GitHubPart::Issue { number, .. }
            | GitHubPart::Pull { number }
            | GitHubPart::Check { number, .. }
            | GitHubPart::Talk { number, .. } => *number,
        };
        let (name, text, revision) = quote::write(self, e, id, &repo, part)?;
        self.reviewed_viewer(e, id, &from, &repo, &me)?;
        let path = files::keep_github(&e.data, &name, &text)?
            .to_string_lossy()
            .into_owned();
        let receipt = quote::Receipt {
            project: id.clone(),
            from,
            repo,
            me,
            number,
            revision,
            hash: quote::hash(&text),
            bytes: text.len(),
        };
        lock(&self.quotes).insert(path.clone(), receipt);
        Ok(Reply::Quote { path, text })
    }
}

fn ms() -> u64 {
    time::millis(&time::now()).unwrap_or(0)
}

/// The task with this pull request, if there is one, hears that it was merged.
fn tell_task(e: &Arc<Engine>, project: &Id, from: &str, repo: &str, pull: Pull) {
    // Match the source of the reply, even if the project changed again.
    let here = |r: &str| from.eq_ignore_ascii_case(r) || repo.eq_ignore_ascii_case(r);
    for t in e.hub.tasks_of(project) {
        let this = |g: &TaskGitHub| g.pull == Some(pull.number) && !g.merged && here(&g.repo);
        if t.github.as_ref().is_some_and(this) {
            e.call(
                Call::PullMerged {
                    task: t.id,
                    pull: pull.clone(),
                },
                nobody(),
            );
        }
    }
}

/// A quote for an existing chat gets the same checks as a new task. Keep network
/// calls off the worker, then check the destination again before claiming it.
pub(crate) struct CheckedQuote {
    path: String,
    chat: Id,
}

impl Pulls {
    pub(crate) fn has_quote(&self, data: &Path, files: &[String]) -> bool {
        files
            .iter()
            .any(|f| lock(&self.quotes).contains_key(f) || files::is_github(data, f))
    }

    pub(crate) fn check_chat_quote(
        &self,
        e: &Arc<Engine>,
        task: &Task,
        files: &[String],
    ) -> Result<CheckedQuote, Problem> {
        let path = files.first().ok_or_else(quote::changed)?;
        let receipt = lock(&self.quotes)
            .get(path)
            .cloned()
            .ok_or_else(quote::changed)?;
        if self.has_quote(&e.data, &files[1..]) {
            return Err(quote::changed());
        }
        receipt.destination(task)?;
        let place = self.here(e, &task.project)?;
        let pull = matches!(receipt.revision, quote::Revision::Pull(_));
        receipt.check(&task.project, &place, receipt.number, pull)?;
        let head = if pull {
            self.on_pull(e, &task.project, &place.repo, receipt.number)?
                .ok_or_else(quote::changed)?
                .0
                .head
        } else {
            None
        };
        receipt.verify(self, e, path, head.as_deref())?;
        Ok(CheckedQuote {
            path: path.clone(),
            chat: task.chat.clone(),
        })
    }

    pub(crate) fn send_checked(
        &self,
        e: &Engine,
        checked: CheckedQuote,
        task: &Task,
        send: impl FnOnce() -> Result<Reply, Problem>,
    ) -> Result<Reply, Problem> {
        if checked.chat != task.chat || task.deleted.is_some() {
            return Err(quote::changed());
        }
        let receipt = lock(&self.quotes)
            .remove(&checked.path)
            .ok_or_else(quote::changed)?;
        receipt.destination(task)?;
        receipt.check_file(e, &checked.path)?;
        let result = send();
        if result.is_err() {
            lock(&self.quotes).insert(checked.path, receipt);
        }
        result
    }
}
