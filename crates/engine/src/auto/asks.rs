//! What is new on GitHub, for the automations that start by it. One loop asks, and only while such an automation is on: one
//! question for a whole repository, "did anything change?", which GitHub doesn't count when nothing did.
//!
//! **Each event starts at most one run.** What was looked at (`Mark`) and what has to start (`Kept::queue`) are written in
//! one go. The numbers and times in a mark are GitHub's own, so the clock of this computer says nothing here.

use super::*;
use crate::pulls::Place;
use github::{Item, Repo, Word};

/// How long between two questions. On the battery each one costs more than it brings.
const PLUGGED: i64 = 2 * 60_000;
const BATTERY: i64 = 10 * 60_000;
/// After errors it doubles, up to this.
const SLOWEST: i64 = 30 * 60_000;
/// So many runs after each other that came from what was made in the user's name while an automation worked: that looks
/// like a circle.
const CIRCLE: u32 = 10;

/// Up to where an automation knows its repository.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(super) struct Mark {
    /// As the user's own Git has it. Another one: it begins again.
    repo: String,
    /// The highest number when it began. Only a higher one is new.
    top: u32,
    /// Everything that changed before this moment was looked at.
    since: String,
    /// What had its run, or never gets one, with when that was.
    done: BTreeMap<String, String>,
}

/// When a project is asked again.
#[derive(Default, Clone, Copy)]
pub(super) struct Turn {
    last: i64,
    due: i64,
    errs: u32,
}

/// Something that happened there.
struct Found {
    key: String,
    /// On GitHub's clock. For a check: when its commit was made, on the clock of whoever made it.
    at: String,
    why: AutoWhy,
    outside: String,
    by: String,
    /// In the user's own name.
    mine: bool,
    /// Good enough for a list, where nobody looks up the rights.
    known: bool,
    pull: Option<u32>,
    issue: Option<u32>,
    commit: Option<String>,
}

/// An automation that starts by GitHub: its number, what it waits for, if anyone counts, and its mark.
type Waits = (Id, GitHubEvent, bool, Option<Mark>);

pub async fn ask(e: Arc<Engine>) {
    loop {
        let asks = e.clone();
        let rest = tokio::task::spawn_blocking(move || {
            asks.auto.send_comments(&asks);
            asks.auto.ask_all(&asks)
        });
        let rest = rest.await.unwrap_or(Some(Duration::from_secs(60)));
        let rests = async {
            match rest {
                Some(d) => tokio::time::sleep(d).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = e.auto.asks.notified() => {}
            _ = rests => {}
        }
    }
}

impl Auto {
    /// Somebody signed in, so what failed before can work now.
    pub fn ask_now(&self) {
        lock(&self.turns).clear();
        self.asks.notify_one();
    }

    /// Gives how long nothing has to be asked. None: until something wakes it.
    fn ask_all(&self, e: &Arc<Engine>) -> Option<Duration> {
        let mut waits: BTreeMap<Id, Vec<Waits>> = BTreeMap::new();
        for k in lock(&self.s).all.iter().filter(|k| k.live()) {
            if let Starts::GitHub { event, anyone } = &k.a.plan.starts {
                let one = (k.a.id.clone(), event.clone(), *anyone, k.mark.clone());
                waits.entry(k.a.plan.project.clone()).or_default().push(one);
            }
        }
        lock(&self.turns).retain(|p, _| waits.contains_key(p));
        if waits.is_empty() {
            return None;
        }
        let battery = crate::awake::on_battery(e.fake) == Some(true);
        let usual = if battery { BATTERY } else { PLUGGED };
        let mut next = i64::MAX;
        for (project, autos) in waits {
            let now = self.clock.now();
            let mut turn = lock(&self.turns).get(&project).copied().unwrap_or_default();
            // The power came back, so it's earlier than it was.
            if turn.errs == 0 {
                turn.due = turn.due.min(turn.last + usual);
            }
            // Before `last`: the clock was set back.
            if now >= turn.due || now < turn.last {
                let asked = self.ask_one(e, &project, &autos);
                turn.errs = if asked.is_err() { turn.errs + 1 } else { 0 };
                turn.last = now;
                turn.due = now + pause(usual, turn.errs);
                // GitHub said itself how long.
                let free = e
                    .pulls
                    .hub
                    .waits()
                    .map_or(0, |s| s as i64 * 1000 + 1000 - time_now() + now);
                turn.due = turn.due.max(free);
                lock(&self.turns).insert(project.clone(), turn);
                self.tell_looked(e, &autos, asked, (turn.due - now) / 1000, battery);
            }
            next = next.min(turn.due);
        }
        if self.clock.pretends() {
            return Some(Duration::from_millis(50));
        }
        // Never longer than a minute, because the power and the clock can change meanwhile. Such a look asks nobody.
        let rest = (next - self.clock.now()).clamp(200, 60_000);
        Some(Duration::from_millis(rest as u64))
    }

    /// Puts down how it went, for the screen.
    fn tell_looked(
        &self,
        e: &Engine,
        autos: &[Waits],
        asked: Result<String, Problem>,
        every: i64,
        battery: bool,
    ) {
        let mut s = lock(&self.s);
        for (id, event, ..) in autos {
            let same = |k: &&mut Kept| {
                k.a.id == *id
                    && k.live()
                    && matches!(&k.a.plan.starts, Starts::GitHub { event: ev, .. } if ev == event)
            };
            let Some(k) = s.all.iter_mut().find(same) else {
                continue;
            };
            let g = k.github();
            (g.every, g.battery) = (every.max(1) as u32, battery);
            match &asked {
                Ok(repo) => {
                    (g.repo, g.looked, g.problem) = (Some(repo.clone()), Some(time::now()), None)
                }
                Err(p) => g.problem = Some(p.clone()),
            }
            let auto = k.a.clone();
            self.tell(e, &auto);
        }
        // Only for the screen, so a full disk is no reason to stop.
        let _ = self.save(&s);
    }

    /// Asks for one project, and lets its automations know. Gives the name of the repository.
    fn ask_one(&self, e: &Arc<Engine>, id: &Id, autos: &[Waits]) -> Result<String, Problem> {
        let project = e.hub.project(id).ok_or_else(no_project)?;
        let place = e.pulls.place(e, &project)?;
        let known = |m: &Option<Mark>| m.clone().filter(|m| m.repo == place.from);
        let mut lists = autos
            .iter()
            .filter(|a| !matches!(a.1, GitHubEvent::Check { .. }))
            .peekable();
        let mut items = vec![];
        if lists.peek().is_some() {
            // Where the one that is furthest behind goes on. All of them new: only where the list is now.
            let since = lists.filter_map(|a| known(&a.3)).map(|m| m.since).min();
            items = e.pulls.hub.changed(&place.repo, since.as_deref())?;
        }
        let mut wrong = None;
        for one in autos {
            let done = match known(&one.3) {
                None => self
                    .begin_here(e, &place, &one.1, &items)
                    .map(|m| (m, vec![], 0)),
                Some(m) => self.news(e, id, &place, one, m, &items),
            };
            match done {
                Ok((mark, causes, strangers)) => self.came(e, one, mark, causes, strangers)?,
                Err(p) => wrong = Some(p),
            }
        }
        wrong.map_or(Ok(place.repo.name().into()), Err)
    }

    /// From now on. Nothing that is there already ever counts.
    fn begin_here(
        &self,
        e: &Engine,
        place: &Place,
        event: &GitHubEvent,
        items: &[Item],
    ) -> Result<Mark, Problem> {
        let hub = &e.pulls.hub;
        let mut mark = Mark {
            repo: place.from.clone(),
            top: 0,
            since: String::new(),
            done: BTreeMap::new(),
        };
        if let GitHubEvent::Check { branch } = event {
            if let Some(b) = broken(e, &place.repo, branch)? {
                mark.done.insert(format!("x{}", b.commit), b.made);
            }
            return Ok(mark);
        }
        let highest = items.iter().map(|i| i.number).max().unwrap_or(0);
        mark.top = hub.newest(&place.repo)?.max(highest);
        // The second after the last change. An empty list: GitHub's own time of now.
        let last = items.first().map(|i| millis(&i.updated) + 1000);
        mark.since = seconds(last.unwrap_or_else(|| time_now() + hub.ahead()));
        Ok(mark)
    }

    /// What has to start, oldest first, with the new mark and how many strangers there were.
    fn news(
        &self,
        e: &Arc<Engine>,
        project: &Id,
        place: &Place,
        (_, event, anyone, _): &Waits,
        mut mark: Mark,
        items: &[Item],
    ) -> Result<(Mark, Vec<Cause>, u32), Problem> {
        let (hub, repo) = (&e.pulls.hub, &place.repo);
        let mut found = vec![];
        match event {
            GitHubEvent::Check { branch } => {
                if let Some(b) = broken(e, repo, branch)?
                    && !mark.done.contains_key(&format!("x{}", b.commit))
                {
                    found.push(of_check(
                        &b,
                        &hub.whys(repo, &b.failed),
                        &name_of(e, repo, branch)?,
                    ));
                }
            }
            GitHubEvent::Talk {} => {
                let me = hub.me()?;
                for i in items
                    .iter()
                    .filter(|i| i.pull && i.open && i.by == me && i.updated >= mark.since)
                {
                    found.extend(
                        hub.words(repo, i.number, &mark.since)?
                            .iter()
                            .map(|w| of_word(i, w, &me)),
                    );
                }
                // What the user says there is an answer to somebody, and no work.
                found.retain(|f| !f.mine);
            }
            GitHubEvent::Issue { .. } | GitHubEvent::Pull {} => {
                let me = hub.me()?;
                let new = items
                    .iter()
                    .filter(|i| i.number > mark.top && i.open && fits(event, i));
                found.extend(new.map(|i| of_item(i, &me)));
            }
        }
        found.retain(|f| !mark.done.contains_key(&f.key));
        found.sort_by(|a, b| (&a.at, &a.key).cmp(&(&b.at, &b.key)));
        let (mut causes, mut strangers) = (vec![], 0);
        for f in found {
            mark.done.insert(f.key.clone(), f.at.clone());
            let check = f.commit.is_some();
            if !f.mine
                && !check
                && !anyone
                && !hub
                    .may_write(repo, &f.by)
                    .map_err(|p| cannot_see(p, repo))?
            {
                strangers += 1;
                continue;
            }
            let mut chain = 0;
            if f.mine || check {
                let at = millis(&f.at) - if check { 0 } else { hub.ahead() };
                if self.ours(e, repo, &f, at) {
                    continue;
                }
                chain = self.chain(at);
            }
            causes.extend(cause(e, project, place, f, chain, false)?);
        }
        if let Some(newest) = items
            .first()
            .filter(|_| !matches!(event, GitHubEvent::Check { .. }))
        {
            mark.since = mark.since.max(newest.updated.clone());
        }
        mark.tidy();
        Ok((mark, causes, strangers))
    }

    /// Keeps what was found, in one go with the mark. When that can't be written, the next look finds it again.
    fn came(
        &self,
        e: &Engine,
        (id, event, anyone, old): &Waits,
        new: Mark,
        causes: Vec<Cause>,
        strangers: u32,
    ) -> Result<(), Problem> {
        let starts = Starts::GitHub {
            event: event.clone(),
            anyone: *anyone,
        };
        let mut s = lock(&self.s);
        // Changed, switched off or begun again in the meantime: then this look was for nothing.
        let same =
            |k: &Kept| k.a.id == *id && k.live() && k.a.plan.starts == starts && k.mark == *old;
        let Some(i) = s.all.iter().position(same) else {
            return Ok(());
        };
        if s.all[i].mark.as_ref() == Some(&new) {
            return Ok(());
        }
        let before = s.all[i].clone();
        let k = &mut s.all[i];
        k.mark = Some(new);
        k.github().strangers += strangers;
        if causes.iter().any(|c| c.chain >= CIRCLE) {
            k.starts_here(self.clock.now());
            let text = "Run after run came from something that was made in your name while an automation worked. That looks \
                        like a circle, so Savrion switched it off";
            (k.a.on, k.a.paused) = (false, Some(text.into()));
        } else {
            k.queue.extend(causes);
        }
        k.a.waiting = k.queue.len() as u32;
        if let Err(p) = self.save(&s) {
            s.all[i] = before;
            return Err(p);
        }
        self.tell(e, &s.all[i].a);
        drop(s);
        self.wake.notify_one();
        Ok(())
    }

    /// An automation made this itself: its task has that pull request or commit, or one of its steps that can reach GitHub
    /// ran at that moment.
    fn ours(&self, e: &Engine, repo: &Repo, f: &Found, at: i64) -> bool {
        let own: Vec<Id> = lock(&self.s).own.keys().cloned().collect();
        own.iter().filter_map(|id| e.hub.task(id)).any(|t| {
            let its = |g: &TaskGitHub| {
                let pull = !g.theirs && g.pull.is_some() && g.pull == f.pull;
                let commit = g.pushed.is_some() && g.head.is_some() && g.head == f.commit;
                g.repo.eq_ignore_ascii_case(repo.name()) && (pull || commit)
            };
            t.github.as_ref().is_some_and(its) || speaks::reached(e, &t, at)
        })
    }

    /// How many runs after each other were started by what was made while one worked, with this one.
    fn chain(&self, at: i64) -> u32 {
        const NEAR: i64 = 5000;
        let during = |r: &AutoRun| {
            let ended = r.ended.as_deref().is_none_or(|t| millis(t) >= at - NEAR);
            millis(&r.began) <= at + NEAR && ended
        };
        let s = lock(&self.s);
        let worked = s
            .all
            .iter()
            .filter(|k| k.a.running.iter().chain(k.a.runs.last()).any(during));
        worked.map(|k| k.chain + 1).max().unwrap_or(0)
    }

    /// What happened there in the last seven days, as far as GitHub still says it, newest last.
    fn last_week(
        &self,
        e: &Engine,
        place: &Place,
        event: &GitHubEvent,
        anyone: bool,
    ) -> Result<Vec<Found>, Problem> {
        let (hub, repo) = (&e.pulls.hub, &place.repo);
        let from = seconds(time_now() + hub.ahead() - 7 * DAY);
        let mut found = vec![];
        match event {
            GitHubEvent::Check { branch } => {
                let name = name_of(e, repo, branch)?;
                for (commit, made, names) in hub.broken_since(repo, &name, &from)? {
                    let failed = names
                        .into_iter()
                        .map(|name| github::Failed { name, id: None })
                        .collect();
                    let url = Some(format!("{}/commit/{commit}", repo.url()));
                    found.push(of_check(
                        &github::Broken {
                            commit,
                            made,
                            failed,
                            url,
                        },
                        &[],
                        &name,
                    ));
                }
            }
            GitHubEvent::Talk {} => {
                let me = hub.me()?;
                for i in hub
                    .changed(repo, Some(&from))?
                    .iter()
                    .filter(|i| i.pull && i.by == me)
                {
                    found.extend(
                        hub.words(repo, i.number, &from)?
                            .iter()
                            .map(|w| of_word(i, w, &me)),
                    );
                }
                found.retain(|f| !f.mine);
            }
            GitHubEvent::Issue { .. } | GitHubEvent::Pull {} => {
                let me = hub.me()?;
                let all = hub.made_since(repo, &from)?;
                found.extend(
                    all.iter()
                        .filter(|i| fits(event, i))
                        .map(|i| of_item(i, &me)),
                );
            }
        }
        found.retain(|f| anyone || f.mine || f.known || f.commit.is_some());
        found.sort_by(|a, b| a.at.cmp(&b.at));
        Ok(found)
    }

    pub(super) fn github_week(
        &self,
        e: &Engine,
        id: &Id,
        event: &GitHubEvent,
        anyone: bool,
    ) -> Result<Vec<(i64, Option<String>)>, Problem> {
        let place = e
            .pulls
            .place(e, &e.hub.project(id).ok_or_else(no_project)?)?;
        let name = |why: AutoWhy| match why {
            AutoWhy::GitHub {
                number: Some(n),
                title,
                ..
            } => Some(format!("#{n} {title}")),
            AutoWhy::GitHub { title, by, .. } => Some(format!("{title} on {by}")),
            _ => None,
        };
        let found = self.last_week(e, &place, event, anyone)?;
        Ok(found
            .into_iter()
            .map(|f| (millis(&f.at), name(f.why)))
            .collect())
    }

    /// The last real event, to try the automation on.
    pub(super) fn last_event(
        &self,
        e: &Arc<Engine>,
        id: &Id,
        event: &GitHubEvent,
        anyone: bool,
    ) -> Result<Cause, Problem> {
        let place = e
            .pulls
            .place(e, &e.hub.project(id).ok_or_else(no_project)?)?;
        let (hub, repo) = (&e.pulls.hub, &place.repo);
        for f in self.last_week(e, &place, event, anyone)?.into_iter().rev() {
            // `known` is only good enough to show: a member of an organisation can be without any right here.
            if !f.mine
                && f.commit.is_none()
                && !anyone
                && !hub
                    .may_write(repo, &f.by)
                    .map_err(|p| cannot_see(p, repo))?
            {
                continue;
            }
            if let Some(c) = cause(e, id, &place, f, 0, true)? {
                return Ok(c);
            }
        }
        let text = "Nothing like this happened on GitHub in the last week, so there is nothing to try it on yet.";
        Err(problem(text, None))
    }
}

impl Mark {
    /// What can't come back anymore doesn't have to be remembered.
    fn tidy(&mut self) {
        // Words are asked from `since` on. An issue or a pull request is known by its number.
        let since = self.since.clone();
        self.done
            .retain(|key, at| !key.starts_with(['c', 'r']) || *at >= since);
        let checks = self.done.iter().filter(|d| d.0.starts_with('x'));
        let mut checks: Vec<(String, String)> =
            checks.map(|(k, at)| (at.clone(), k.clone())).collect();
        checks.sort();
        for (_, key) in checks.iter().rev().skip(100) {
            self.done.remove(key);
        }
        let mut numbers: Vec<u32> = self
            .done
            .keys()
            .filter_map(|k| k.strip_prefix('i')?.parse().ok())
            .collect();
        numbers.sort_unstable();
        if numbers.len() > 2000 {
            let old = &numbers[..numbers.len() - 1000];
            self.top = self.top.max(old.last().copied().unwrap_or(0));
            old.iter()
                .for_each(|n| drop(self.done.remove(&format!("i{n}"))));
        }
    }
}

/// How long until the next question, after so many errors in a row.
fn pause(usual: i64, errs: u32) -> i64 {
    (usual << errs.saturating_sub(1).min(8)).min(SLOWEST)
}

fn time_now() -> i64 {
    millis(&time::now())
}

/// As GitHub writes a time.
fn seconds(ms: i64) -> String {
    format!("{}Z", text_of(ms).get(..19).unwrap_or_default())
}

fn cannot_see(p: Problem, repo: &Repo) -> Problem {
    if p.kind != ProblemKind::GithubNoRights {
        return p;
    }
    let text = format!(
        "Your account can't see who has write rights in {}, so what others do there starts nothing. “Everybody” works without that.",
        repo.name()
    );
    Problem { text, ..p }
}

fn name_of(e: &Engine, repo: &Repo, branch: &Option<String>) -> Result<String, Problem> {
    branch
        .clone()
        .map_or_else(|| e.pulls.hub.main_branch(repo), Ok)
}

/// The newest commit of the branch, only when its checks are done and one failed.
fn broken(
    e: &Engine,
    repo: &Repo,
    branch: &Option<String>,
) -> Result<Option<github::Broken>, Problem> {
    let name = name_of(e, repo, branch)?;
    Ok(e.pulls
        .hub
        .broken(repo, &name)?
        .filter(|b| !b.failed.is_empty()))
}

fn fits(event: &GitHubEvent, i: &Item) -> bool {
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    let labelled = |l: &String| i.labels.iter().any(|is| same(is, l));
    !i.bot
        && match event {
            GitHubEvent::Issue { label } => !i.pull && label.as_ref().is_none_or(labelled),
            GitHubEvent::Pull {} => i.pull,
            _ => false,
        }
}

// ---------- what happened, in the words of others. `words::message` puts all of it in a fence.

fn of_item(i: &Item, me: &str) -> Found {
    Found {
        key: format!("i{}", i.number),
        at: i.created.clone(),
        why: AutoWhy::GitHub {
            what: if i.pull {
                GitHubNews::Pull
            } else {
                GitHubNews::Issue
            },
            number: Some(i.number),
            title: i.title.clone(),
            by: i.by.clone(),
            url: page(&i.url),
            tried: false,
        },
        outside: format!("Title: {}\nWritten by: {}\n\n{}", i.title, i.by, i.text),
        by: i.by.clone(),
        mine: i.by == me,
        known: i.known,
        pull: i.pull.then_some(i.number),
        issue: (!i.pull).then_some(i.number),
        commit: None,
    }
}

fn of_word(i: &Item, w: &Word, me: &str) -> Found {
    let mut text = format!("On the pull request: {}\nWritten by: {}\n", i.title, w.by);
    match w.says.as_deref() {
        Some("APPROVED") => text += "The review approves it.\n",
        Some("CHANGES_REQUESTED") => text += "The review asks for changes.\n",
        _ => {}
    }
    text += &format!("\n{}\n", w.text);
    for (place, said) in &w.lines {
        text += &format!("\nAt {place}:\n{said}\n");
    }
    Found {
        key: w.id.clone(),
        at: w.at.clone(),
        why: AutoWhy::GitHub {
            what: w.what,
            number: Some(i.number),
            title: i.title.clone(),
            by: w.by.clone(),
            url: w.url.as_deref().and_then(page),
            tried: false,
        },
        outside: text,
        by: w.by.clone(),
        // Two programs that answer each other never stop, so those count as little as the user's own words.
        mine: w.by == me || w.bot,
        known: w.known,
        pull: Some(i.number),
        issue: None,
        commit: None,
    }
}

fn of_check(b: &github::Broken, whys: &[(String, CiWhy)], branch: &str) -> Found {
    let names: Vec<&str> = b.failed.iter().map(|f| f.name.as_str()).collect();
    let mut text = format!(
        "Branch: {branch}\nCommit: {}\nFailed: {}\n",
        b.commit,
        names.join(", ")
    );
    for (name, why) in whys {
        if let Some(line) = &why.line {
            text += &format!(
                "\nThe log of {name} says:\n{line}\n{}\n",
                why.after.join("\n")
            );
        }
        if let Some(place) = &why.place {
            text += &format!("It names this place: {place}\n");
        }
    }
    Found {
        key: format!("x{}", b.commit),
        at: b.made.clone(),
        why: AutoWhy::GitHub {
            what: GitHubNews::Check,
            number: None,
            title: names.join(", "),
            by: branch.into(),
            url: b.url.clone(),
            tried: false,
        },
        outside: text,
        by: String::new(),
        mine: false,
        known: false,
        pull: None,
        issue: None,
        commit: Some(b.commit.clone()),
    }
}

fn page(url: &str) -> Option<String> {
    url.starts_with("https://github.com/").then(|| url.into())
}

/// Ready to start. None: its pull request isn't open anymore.
fn cause(
    e: &Arc<Engine>,
    project: &Id,
    place: &Place,
    mut f: Found,
    chain: u32,
    tried: bool,
) -> Result<Option<Cause>, Problem> {
    if let AutoWhy::GitHub { tried: is, .. } = &mut f.why {
        *is = tried;
    }
    let on = match (f.pull, f.issue) {
        (Some(n), _) => match e.pulls.on_pull(e, project, &place.repo, n)? {
            Some((on, _)) => Some(on),
            None => return Ok(None),
        },
        (None, Some(n)) => Some(e.pulls.on_issue(&place.repo, n)),
        _ => None,
    };
    Ok(Some(Cause {
        why: f.why,
        late: None,
        outside: Some(f.outside),
        repo: Some(place.repo.name().into()),
        on,
        chain,
        tried,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_less_often_after_errors() {
        let minutes = |usual, errs| pause(usual, errs) / 60_000;
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 60].map(|n| minutes(PLUGGED, n)),
            [2, 2, 4, 8, 16, 30, 30]
        );
        assert_eq!([0, 1, 2, 3].map(|n| minutes(BATTERY, n)), [10, 10, 20, 30]);
    }

    #[test]
    fn a_mark_remembers_what_can_come_back() {
        let since = "2026-12-14T07:00:00Z".to_string();
        let mut m = Mark {
            repo: "a/b".into(),
            top: 5,
            since,
            done: BTreeMap::new(),
        };
        for (key, at) in [
            ("c1", "2026-12-14T06:59:59Z"),
            ("r2", "2026-12-14T07:00:00Z"),
            ("xabc", "2025"),
            ("i6", "2025"),
        ] {
            m.done.insert(key.into(), at.into());
        }
        m.tidy();
        assert_eq!(m.done.keys().collect::<Vec<_>>(), ["i6", "r2", "xabc"]);
        (10..2200).for_each(|n| drop(m.done.insert(format!("i{n}"), String::new())));
        m.tidy();
        // What fell off is below `top`, so it isn't new either.
        assert_eq!(m.top, 1199);
        assert!(m.done.contains_key("i1200") && !m.done.contains_key("i1199"));
    }
}
