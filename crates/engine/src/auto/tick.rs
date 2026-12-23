//! The one loop that starts, follows and ends runs.

use super::*;
use crate::ground::{Ground, Seen};
use agents::run::Ran;

/// Later than this is worth a word about why.
const LATE: i64 = 2 * 60_000;
/// The longest the loop sleeps while something can start. So it also notices a clock or time zone that changed.
const LOOK: Duration = Duration::from_secs(30);
/// What one look can add to the time an agent worked. A computer that slept in between doesn't count as work.
const STEP: i64 = 60_000;

/// What a look at everything asks for. It happens after the list is saved and let go.
enum Act {
    Start(Id),
    Look(Id),
    GoOn(Id),
    Stop(Id),
}

type Tasks = HashMap<Id, Task>;

// A scheduled first message is Answered before its first turn. A cancellation
// can leave the same state and settings events, but still no completed turn.
pub(super) fn observed(t: &Task, started: impl FnOnce() -> bool) -> bool {
    let first = t.queue.first();
    if first.is_some_and(|q| q.schedule.is_some()) {
        return false;
    }
    // One that waits for the internet is Answered too.
    let waits = first.is_some_and(|q| q.offline == Some(true));
    if t.state == TaskState::Answered && (waits || t.since == t.created) {
        return t.seq != 0 && started();
    }
    true
}

pub(super) fn has_turn(extra: Option<&store::Extra>) -> bool {
    extra.is_some_and(|x| x.turn != 0 || !x.start.is_empty())
}

/// Runs as long as the engine does.
pub async fn run(e: Arc<Engine>) {
    loop {
        let looks = e.clone();
        let _ = tokio::task::spawn_blocking(move || looks.auto.tick(&looks)).await;
        let rest = e.auto.rest();
        let rests = async {
            match rest {
                Some(d) => tokio::time::sleep(d).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = e.auto.wake.notified() => {}
            // A task says a lot in a short time. Now and then is enough.
            _ = e.hub.tasks_changed() => tokio::time::sleep(Duration::from_millis(150)).await,
            _ = rests => {}
        }
    }
}

fn busy(s: TaskState) -> bool {
    matches!(
        s,
        TaskState::Starting | TaskState::Working | TaskState::Question
    )
}

/// How long a choice in Full access can take at most before it's clear that somebody keeps it open.
const DECIDES: u64 = 90_000;

/// The question that shows now is answered without the user (`task/away.rs`).
fn decides(e: &Engine, t: &Task) -> bool {
    let choice = |q: &Question| {
        q.kind == QuestionKind::Choice && q.asked.as_str() > time::ago(DECIDES).as_str()
    };
    t.setting == Setting::OnItsOwn
        && t.capped.is_none()
        && !e.allowed.waits()
        && t.question.as_ref().is_some_and(choice)
}

/// Something came in. Every automation of the project that waits for it gets its own run, one by one.
fn happened(s: &mut State, project: &Id, cause: impl Fn(&Starts) -> Option<Cause>) {
    for k in s
        .all
        .iter_mut()
        .filter(|k| k.live() && k.a.plan.project == *project)
    {
        if let Some(c) = cause(&k.a.plan.starts) {
            k.queue.push(c);
        }
    }
}

impl Auto {
    pub(super) fn hint(&self) {
        self.wake.notify_one();
    }

    /// One look at everything. Runs on a thread that may wait, and never twice at once.
    fn tick(&self, e: &Arc<Engine>) {
        let now = self.clock.now();
        let mut s = lock(&self.s);
        if s.all.is_empty() {
            s.known = None;
            s.last = Some(now);
            return;
        }
        let before = s.all.clone();
        let tasks: Tasks = e
            .hub
            .tasks()
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();
        self.tasks_ended(e, &mut s, &tasks);
        let closed = self.files_changed(e, &mut s, &tasks, now);
        let mut acts = vec![];
        for i in 0..s.all.len() {
            self.follow(e, &mut s, i, &tasks, now, &mut acts);
            let last = s.last;
            self.due(&mut s.all[i], now, last, closed);
            if let Some(run) = s.all[i].a.running.clone()
                && run.state == AutoState::Starting
                && s.begun.insert(run.id)
            {
                let k = &s.all[i];
                let look =
                    k.a.plan.first.is_some() && k.meter.found.is_none() && run.task.is_none();
                let id = k.a.id.clone();
                acts.push(if look { Act::Look(id) } else { Act::Start(id) });
            }
            let k = &mut s.all[i];
            k.a.waiting = (k.queue.len()
                + usize::from(!k.changed.is_empty() && k.a.running.is_some()))
                as u32;
            s.all[i].a.next = self.next(&s.all[i], now);
        }
        // Deleted long ago.
        let old = |k: &Kept| {
            let long = |at: &str| millis(at) + (task::KEEP as i64) < now;
            k.a.deleted.as_deref().is_some_and(long) && k.a.running.is_none()
        };
        for k in s.all.iter().filter(|k| old(k)) {
            let _ = std::fs::remove_file(runs_file(&self.dir, &k.a.id));
        }
        s.all.retain(|k| !old(k));
        s.last = Some(now);

        let same = |a: &Kept, b: &Kept| {
            a.a == b.a
                && a.seen == b.seen
                && a.changed == b.changed
                && a.queue.len() == b.queue.len()
        };
        if before.len() != s.all.len() || before.iter().zip(&s.all).any(|(a, b)| !same(a, b)) {
            if self.save(&s).is_err() {
                // What isn't written could start twice after a restart. So nothing starts, and the next look tries again.
                for act in &acts {
                    if let Act::Start(id) | Act::Look(id) = act
                        && let Some(run) = s
                            .all
                            .iter()
                            .find(|k| k.a.id == *id)
                            .and_then(|k| k.a.running.clone())
                    {
                        s.begun.remove(&run.id);
                    }
                }
                s.all = before;
                return;
            }
            for k in s.all.iter().filter(|k| k.a.deleted.is_none()) {
                if before
                    .iter()
                    .find(|b| b.a.id == k.a.id)
                    .is_none_or(|b| b.a != k.a)
                {
                    self.tell(e, &k.a);
                }
            }
        }
        drop(s);
        for act in acts {
            match act {
                Act::Start(id) => self.start(e, &id),
                Act::Look(id) => self.look(e, &id),
                Act::GoOn(task) => e.call(Call::TaskContinue { task }, nobody()),
                Act::Stop(task) => e.call(Call::TaskStop { task }, nobody()),
            }
        }
    }

    /// Tasks that ended since the last look, for the automations that wait for that.
    fn tasks_ended(&self, e: &Engine, s: &mut State, tasks: &Tasks) {
        let mut now = HashMap::with_capacity(tasks.len());
        let known = s.known.take();
        for t in tasks.values() {
            // Only ambiguous answers need the shared turn data.
            if !observed(t, || has_turn(lock(&e.extras).get(&t.id))) {
                continue;
            }
            now.insert(t.id.clone(), t.state);
            // The first look only learns how things are.
            let Some(known) = known.as_ref().filter(|_| t.deleted.is_none()) else {
                continue;
            };
            let was = known.get(&t.id).copied();
            let done = was.is_none_or(busy)
                && matches!(
                    t.state,
                    TaskState::Ready | TaskState::Answered | TaskState::Done
                );
            let merged =
                was.is_some_and(|w| w != TaskState::Merged) && t.state == TaskState::Merged;
            if let Some(auto) = s.own.get(&t.id).cloned() {
                // Automations never start each other, nor themselves with their own work.
                if merged {
                    s.merged.insert(t.project.clone(), auto);
                }
                continue;
            }
            let wanted =
                |starts: &Starts| matches!(starts, Starts::Task { merged: m } if *m == merged);
            let waits =
                |k: &Kept| k.live() && k.a.plan.project == t.project && wanted(&k.a.plan.starts);
            if (done || merged) && s.all.iter().any(waits) {
                let extra = lock(&e.extras).get(&t.id).cloned();
                let outside = about(e, t, merged, extra);
                happened(s, &t.project, |starts| {
                    let why = AutoWhy::Task {
                        task: t.id.clone(),
                        title: t.title.clone(),
                        merged,
                    };
                    wanted(starts).then(|| Cause::new(why, None, outside.clone()))
                });
            }
        }
        s.known = Some(now);
    }

    /// Gives true when files changed before this engine began.
    fn files_changed(&self, e: &Arc<Engine>, s: &mut State, tasks: &Tasks, now: i64) -> bool {
        let wanted: BTreeSet<Id> = s
            .all
            .iter()
            .filter(|k| k.live() && matches!(k.a.plan.starts, Starts::Files { .. }))
            .map(|k| k.a.plan.project.clone())
            .collect();
        s.watched.retain(|p, _| wanted.contains(p));
        let (first, mut found) = (s.last.is_none(), false);
        // Its agent in the project's own folder, or the command that looks first. Without this it would start itself.
        for k in &s.all {
            if k.a.running.as_ref().is_some_and(|r| match r.state {
                AutoState::Waiting => false,
                AutoState::Looking => true,
                _ => k.a.plan.works == Some(WorksIn::Folder),
            }) {
                s.inside.insert(k.a.plan.project.clone(), Instant::now());
            }
        }
        s.inside.retain(|p, _| wanted.contains(p));
        for id in wanted {
            let Some(project) = e.hub.project(&id) else {
                continue;
            };
            // Halfway a merge we can't tell yet whose work it is.
            if tasks
                .values()
                .any(|t| t.project == id && t.merge.as_ref().is_some_and(|m| m.started))
            {
                continue;
            }
            if !s.watched.contains_key(&id) {
                let file = self.dir.join("files").join(format!("{id}.json"));
                let Ok(w) = watch::Watched::new(e, &project, file, !first) else {
                    continue;
                };
                s.watched.insert(id.clone(), w);
            }
            let Some(w) = s.watched.get_mut(&id) else {
                continue;
            };
            let own = s.inside.get(&id);
            let finished = own.is_some_and(|at| at.elapsed() > Duration::from_secs(3));
            let changes = w.changes(e, &project, finished);
            if own.is_some() {
                if finished && !w.moves() {
                    s.inside.remove(&id);
                }
                continue;
            }
            if changes.is_empty() {
                continue;
            }
            found = true;
            let own = s.merged.remove(&id);
            let any = computer::ignores_case(project.folder.as_ref());
            for k in s
                .all
                .iter_mut()
                .filter(|k| k.live() && k.a.plan.project == id)
            {
                let Starts::Files { only, .. } = &k.a.plan.starts else {
                    continue;
                };
                let mut count = changes
                    .iter()
                    .filter(|n| watch::counts(only.as_deref(), n, any))
                    .peekable();
                if own.as_ref() != Some(&k.a.id) && count.peek().is_some() {
                    k.moved = now;
                    k.changed.extend(count.cloned());
                }
            }
        }
        first && found
    }

    /// Begins a run when something is due and none goes on.
    fn due(&self, k: &mut Kept, now: i64, last: Option<i64>, closed: bool) {
        if !k.live() {
            return;
        }
        k.seen = when::seen(k.seen, now);
        k.moved = k.moved.min(now);
        match &k.a.plan.starts {
            Starts::Time { every } => {
                let zone = |t| self.clock.zone(t);
                if when::next(every, k.seen, &zone).is_none_or(|t| t > now) {
                    return;
                }
                let missed = when::between(every, k.seen, now, &zone);
                let planned = missed.last().copied().unwrap_or(now);
                k.seen = now;
                if let Some(run) = &mut k.a.running {
                    run.skipped += missed.len() as u32;
                    return;
                }
                let late = (now - planned > LATE).then(|| {
                    let why = match last {
                        _ if planned < self.began => "Savrion or this computer was off",
                        Some(last) if planned > last => {
                            "This computer was asleep, or its clock changed"
                        }
                        _ => "The clock or time zone of this computer changed",
                    };
                    AutoLate {
                        planned: text_of(planned),
                        why: why.into(),
                    }
                });
                if late.is_none() || k.a.plan.catch_up {
                    k.begin(now, Cause::new(AutoWhy::Time {}, late, None));
                }
            }
            Starts::Files { quiet, .. } => {
                if closed && !k.a.plan.catch_up {
                    k.changed.clear();
                }
                if k.changed.is_empty()
                    || k.a.running.is_some()
                    || now - k.moved < i64::from(*quiet) * 60_000
                {
                    return;
                }
                let all = std::mem::take(&mut k.changed);
                let count = all.len() as u32;
                let why = AutoWhy::Files {
                    files: all.into_iter().take(100).collect(),
                    count,
                };
                k.begin(now, Cause::new(why, None, None));
            }
            Starts::Hand {} | Starts::Task { .. } | Starts::GitHub { .. } => {}
        }
        if k.a.running.is_none() && !k.queue.is_empty() {
            let cause = k.queue.remove(0);
            k.begin(now, cause);
        }
    }

    /// Looks how the run of an automation is doing.
    fn follow(
        &self,
        e: &Engine,
        s: &mut State,
        i: usize,
        tasks: &Tasks,
        now: i64,
        acts: &mut Vec<Act>,
    ) {
        let last = s.last;
        let Some(run) = s.all[i].a.running.clone() else {
            return;
        };
        let ours = s.begun.contains(&run.id);
        let there = run.task.as_ref().and_then(|id| tasks.get(id));
        let Some(t) = there else {
            if !ours {
                // Savrion closed while it looked, or before its task began. It begins now, with the same numbers.
                if let Some(r) = &mut s.all[i].a.running {
                    r.state = AutoState::Starting;
                }
            } else if run.task.is_some() && run.state != AutoState::Starting {
                self.end(
                    e,
                    s,
                    i,
                    now,
                    AutoState::Stopped,
                    "Its task is gone".into(),
                    None,
                );
            }
            return;
        };
        s.begun.insert(run.id.clone());
        if t.deleted.is_some() {
            return self.end(
                e,
                s,
                i,
                now,
                AutoState::Stopped,
                "You deleted its task".into(),
                None,
            );
        }
        // Cut off by a restart of Savrion: it goes on by itself.
        let restarted = |p: &Problem| p.kind == ProblemKind::EngineRestarted;
        let cut = t.state == TaskState::Stopped || t.problem.as_ref().is_some_and(restarted);
        if !ours {
            if let Ok((events, _)) = e.store.read(&t.chat, None, u32::MAX) {
                s.all[i].meter.ms = words::spent(&events).0;
            }
            if cut {
                s.again.insert(run.id.clone(), Instant::now());
                acts.push(Act::GoOn(t.id.clone()));
                return;
            }
        }
        if let Some(since) = s.again.get(&run.id) {
            if cut && since.elapsed() < Duration::from_secs(20) {
                return;
            }
            s.again.remove(&run.id);
        }
        let Kept { a, meter, .. } = &mut s.all[i];
        let Some(r) = &mut a.running else { return };
        // How much of the plan it used.
        if let Some(l) = plan(e, t.agent, &t.account) {
            meter.heard(l);
        }
        // It waits for the internet, so it isn't done.
        if t.state == TaskState::Answered && t.queue.iter().any(|q| q.offline == Some(true)) {
            (r.state, r.text) = (AutoState::Working, "Goes when you’re online".into());
            return;
        }
        match t.state {
            TaskState::Starting | TaskState::Working => {
                if r.state == AutoState::Working {
                    meter.ms += last.map_or(0, |l| (now - l).clamp(0, STEP)) as u64;
                }
                r.state = AutoState::Working;
                r.text.clear();
                let limit = a.plan.limit;
                let minutes = limit.minutes.filter(|m| meter.ms >= u64::from(*m) * 60_000);
                let percent = limit
                    .percent
                    .filter(|p| meter.used.is_some_and(|u| u >= *p as f32));
                let over = match (minutes, percent) {
                    (Some(1), _) => "Stopped at your limit of 1 minute".into(),
                    (Some(m), _) => format!("Stopped at your limit of {m} minutes"),
                    (_, Some(p)) => format!("Stopped at your limit of about {p}% of the plan"),
                    _ => return,
                };
                if meter.limit.replace(over).is_none() {
                    acts.push(Act::Stop(t.id.clone()));
                }
            }
            // In Full access a choice answers itself after a while, so nobody has to come.
            TaskState::Question if decides(e, t) => {
                r.state = AutoState::Working;
                r.text.clear();
            }
            TaskState::Question => {
                r.state = AutoState::Waiting;
                let asks = t.question.as_ref().and_then(|q| q.parts.first());
                r.text = asks.map(|p| p.title.clone()).unwrap_or_default();
            }
            TaskState::Failed => {
                let p = t
                    .problem
                    .clone()
                    .unwrap_or_else(|| problem("Its task failed.", None));
                self.end(e, s, i, now, AutoState::Failed, p.text, p.detail);
            }
            TaskState::Stopped => {
                let text = meter
                    .limit
                    .clone()
                    .unwrap_or_else(|| "You stopped it".into());
                self.end(e, s, i, now, AutoState::Stopped, text, None);
            }
            TaskState::Ready
            | TaskState::Answered
            | TaskState::Done
            | TaskState::Merging
            | TaskState::Merged => {
                self.end(e, s, i, now, AutoState::Done, String::new(), None);
            }
        }
    }

    /// The run is over. First it's written in its own file, and only then it leaves the list. `text` empty: what the
    /// agent said.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn end(
        &self,
        e: &Engine,
        s: &mut State,
        i: usize,
        now: i64,
        state: AutoState,
        text: String,
        detail: Option<String>,
    ) {
        let k = &mut s.all[i];
        let Some(mut r) = k.a.running.clone() else {
            return;
        };
        (r.state, r.ended, r.text, r.detail) = (state, Some(text_of(now)), text, detail);
        (r.ms, r.used, r.used_of) = (k.meter.ms, k.meter.used, k.meter.used_of.clone());
        if let Some(t) = r.task.as_ref().and_then(|t| e.hub.task(t)) {
            r.lines = t.lines;
            if let Ok((events, _)) = e.store.read(&t.chat, None, u32::MAX) {
                let (ms, tokens) = words::spent(&events);
                (r.ms, r.tokens) = (if ms > 0 { ms } else { r.ms }, tokens);
                (r.left, r.decided) = words::alone(&events);
                r.comments = comments(e, &t, &events, k.meter.cause.as_ref());
                if r.text.is_empty() {
                    r.text = words::came_to(&events).unwrap_or_default();
                }
            }
        }
        if r.text.is_empty() {
            r.text = "Done".into();
        }
        if add_run(&self.dir, &r).is_err() {
            // The disk is full. It stays in the list, and the next look tries again.
            return;
        }
        match state {
            AutoState::Failed => k.a.fails += 1,
            AutoState::Done | AutoState::Nothing => k.a.fails = 0,
            _ => {}
        }
        if let Some(n) = k.a.plan.pause_after.filter(|n| k.a.on && k.a.fails >= *n) {
            let times = if n == 1 {
                "It failed once".into()
            } else {
                format!("It failed {n} times in a row")
            };
            (k.a.on, k.a.paused) = (
                false,
                Some(format!("{times}, so Savrion switched it off, as you chose")),
            );
        }
        if k.may_post() && state == AutoState::Done && !r.comments.is_empty() {
            s.sends.push((k.a.id.clone(), r.clone()));
            self.asks.notify_one();
        }
        k.a.runs.push(r.clone());
        if k.a.runs.len() > SHOWN {
            k.a.runs.remove(0);
        }
        (k.a.running, k.meter) = (None, Meter::default());
        k.a.next = k.a.next.take().filter(|_| k.a.on);
        s.looks.remove(&r.id);
        s.begun.remove(&r.id);
        s.again.remove(&r.id);
    }

    /// Starts the task of a run. Its number is written down first, so after a crash we know whether it began.
    fn start(&self, e: &Arc<Engine>, id: &Id) {
        let mut s = lock(&self.s);
        let Some(k) = s.all.iter_mut().find(|k| k.a.id == *id) else {
            return;
        };
        let (Some(run), Some(cause)) = (&mut k.a.running, k.meter.cause.clone()) else {
            return;
        };
        let (task, run) = (
            run.task.get_or_insert_with(time::new_id).clone(),
            run.id.clone(),
        );
        let (p, found) = (k.a.plan.clone(), k.meter.found.clone());
        let may_post = k.may_post();
        k.meter.plan =
            plan(e, p.agent, &e.accounts.of_project(p.agent, &p.project)).map(|l| l.used);
        s.own.insert(task.clone(), id.clone());
        let written = self.save(&s);
        drop(s);
        let started = written.and_then(|()| {
            let call = Call::TaskStart {
                subagent_model: None,
                project: p.project,
                text: words::message(&p.text, &cause, found.as_deref(), may_post),
                files: vec![],
                agent: p.agent,
                model: p.model,
                effort: p.effort,
                // Exactly what the user chose. `start_task` refuses what can't be chosen.
                setting: p.setting,
                // A task from GitHub always gets its own copy, as `check` says too.
                works: Some(
                    p.works
                        .filter(|_| cause.repo.is_none())
                        .unwrap_or(WorksIn::Copy),
                ),
                after_plan: p.after_plan,
                account: None,
                send: None,
                from: None,
            };
            e.start_on(call, Some((task.clone(), p.name)), cause.on, None)
        });
        let mut s = lock(&self.s);
        let still = |k: &Kept| k.a.id == *id && k.a.running.as_ref().is_some_and(|r| r.id == run);
        let Some(i) = s.all.iter().position(still) else {
            // Stopped in the meantime.
            drop(s);
            return e.call(Call::TaskStop { task }, nobody());
        };
        if let Some(r) = &mut s.all[i].a.running {
            match started {
                Ok(_) => r.state = AutoState::Working,
                Err(p) => {
                    r.task = None;
                    self.end(
                        e,
                        &mut s,
                        i,
                        self.clock.now(),
                        AutoState::Failed,
                        p.text,
                        p.detail,
                    );
                }
            }
        }
        let _ = self.save(&s);
        self.tell(e, &s.all[i].a);
        self.wake.notify_one();
    }

    /// Runs the user's command first. Nothing printed: no agent starts, and it costs nothing.
    fn look(&self, e: &Arc<Engine>, id: &Id) {
        let mut s = lock(&self.s);
        let Some(k) = s.all.iter_mut().find(|k| k.a.id == *id) else {
            return;
        };
        let since = millis(k.a.runs.last().map_or(&k.a.created, |r| &r.began));
        let (Some(run), Some(command)) = (&mut k.a.running, &k.a.plan.first) else {
            return;
        };
        run.state = AutoState::Looking;
        let (run, line) = (run.id.clone(), with_last(command, since));
        let (project, auto) = (e.hub.project(&k.a.plan.project), k.a.clone());
        let stop = Arc::new(Notify::new());
        s.looks.insert(run.clone(), stop.clone());
        self.tell(e, &auto);
        drop(s);
        let (e, id) = (e.clone(), id.clone());
        tokio::spawn(async move {
            let ran = match &project {
                Some(p) => Some(
                    agents::run::check(Path::new(&p.folder), &line, ALWAYS, &stop, |_| {}).await,
                ),
                None => None,
            };
            let done = move || {
                e.auto.looked(&e, &id, &run, project.as_ref(), ran);
                Ok(())
            };
            let _ = blocking(done).await;
        });
    }

    fn looked(&self, e: &Engine, id: &Id, run: &Id, project: Option<&Project>, ran: Option<Ran>) {
        use AutoState::*;
        // Secrets of the project never end up in our files.
        let output = match (project, &ran) {
            (Some(p), Some(r)) => hidden(e, p, r.output.trim()),
            _ => Ok(String::new()),
        };
        let mut s = lock(&self.s);
        let still = |k: &Kept| k.a.id == *id && k.a.running.as_ref().is_some_and(|r| r.id == *run);
        let Some(i) = s.all.iter().position(still) else {
            return;
        };
        s.looks.remove(run);
        let (state, text, detail) = match (ran, output) {
            (None, _) => (Failed, no_project().text, None),
            (_, Err(p)) => (Failed, p.text, p.detail),
            (Some(r), Ok(output)) => match (r.ended, r.code) {
                (Some(Ended::Stopped), _) => (Stopped, "You stopped it".into(), None),
                (Some(Ended::NotStarted(why)), _) => (
                    Failed,
                    "The command that looks first couldn't start".into(),
                    Some(why),
                ),
                (None, Some(0)) if output.is_empty() => (Nothing, "Nothing to do".into(), None),
                (None, Some(0)) => {
                    s.all[i].meter.found = Some(output);
                    (Starting, String::new(), None)
                }
                (_, code) => {
                    let code = code.map_or(String::new(), |c| format!(", with code {c}"));
                    (
                        Failed,
                        format!("The command that looks first failed{code}"),
                        words::tail(&output, 4000),
                    )
                }
            },
        };
        if state == Starting {
            if let Some(r) = &mut s.all[i].a.running {
                r.state = Starting;
            }
            // The loop starts the task: only one place does that.
            s.begun.remove(run);
        } else {
            self.end(e, &mut s, i, self.clock.now(), state, text, detail);
        }
        let _ = self.save(&s);
        self.tell(e, &s.all[i].a);
        drop(s);
        self.wake.notify_one();
    }

    /// How long nothing has to be looked at. None: until something wakes the loop.
    fn rest(&self) -> Option<Duration> {
        let s = lock(&self.s);
        if self.clock.pretends() {
            return Some(Duration::from_millis(50));
        }
        if !s.inside.is_empty() || s.watched.values().any(|w| w.moves()) {
            return Some(Duration::from_secs(1));
        }
        let timed = |k: &Kept| {
            k.live() && matches!(k.a.plan.starts, Starts::Time { .. } | Starts::Files { .. })
        };
        if !s.all.iter().any(|k| k.a.running.is_some() || timed(k)) {
            return None;
        }
        let now = self.clock.now();
        let next = s
            .all
            .iter()
            .filter_map(|k| k.a.next.as_deref())
            .map(millis)
            .min();
        Some(
            next.map_or(LOOK, |t| {
                Duration::from_millis((t - now).max(0) as u64 + 20)
            })
            .min(LOOK),
        )
    }
}

/// What the agent wants to say on GitHub. A value of the project's own `.env` never goes along.
fn comments(e: &Engine, t: &Task, events: &[Event], cause: Option<&Cause>) -> Vec<AutoComment> {
    let usual = cause.and_then(|c| match c.why {
        AutoWhy::GitHub { number, .. } => number,
        _ => None,
    });
    let all = posts::named(words::last(events).unwrap_or_default(), usual);
    let comment = |(number, text): (u32, String)| {
        let shown = e.store.hidden(&t.chat, &text);
        let held = shown != text;
        AutoComment {
            repo: cause.and_then(|c| c.repo.clone()),
            number,
            text: shown,
            state: CommentState::Draft,
            url: None,
            problem: held.then(|| {
                "A secret of this project stood in it. Savrion took it out, so read it first."
                    .into()
            }),
        }
    };
    all.into_iter().map(comment).collect()
}

/// What a finished task did, for an automation that starts after it: the last words of its agent, and its changes when
/// they aren't in the project yet.
fn about(e: &Engine, t: &Task, merged: bool, extra: Option<store::Extra>) -> Option<String> {
    let (events, _) = e.store.read(&t.chat, None, 400).ok()?;
    let said = events.iter().rev().find_map(|ev| match &ev.body {
        Body::Agent { text, .. } if ev.helper.is_none() => Some(text),
        _ => None,
    });
    let mut all = said
        .map(|s| format!("The last message of its agent:\n{s}\n"))
        .unwrap_or_default();
    let start = extra
        .as_ref()
        .map(|x| x.start.clone())
        .filter(|s| !s.is_empty());
    let ground = extra.map_or(Ground::Copy, |x| Ground::of(t, &x));
    let Seen { files, state, .. } = start
        .as_ref()
        .and_then(|start| ground.files(e, &t.id, start).ok())
        .unwrap_or_default();
    // What was done in the folder itself is there already.
    let merged = merged || t.works != WorksIn::Copy;
    if !files.is_empty() {
        all += match merged {
            true => "\nIts changes are in the project now:\n",
            false => "\nIts changes aren't merged, so they aren't in your copy:\n",
        };
        for f in &files {
            all += &format!("{} +{} -{}\n", f.path, f.added, f.removed);
        }
        // The message cuts it there too, so no reason to make more.
        for f in files.iter().filter(|f| !f.binary && !merged) {
            if all.len() > 80_000 {
                break;
            }
            let from = start.as_deref().unwrap_or_default();
            let diff = ground.diff(e, &t.id, from, &state, &f.path);
            all += &format!("\n{}", diff.unwrap_or_default());
        }
    }
    Some(e.store.hidden(&t.chat, &all)).filter(|a| !a.is_empty())
}

#[cfg(test)]
mod first_turn {
    use super::*;

    fn setup(path: &Path) -> Arc<Engine> {
        let e = Engine::open(path, true).unwrap();
        let project = Project {
            id: "p".into(),
            name: "test".into(),
            folder: path.to_string_lossy().into_owned(),
            base: None,
            tasks: 0,
            used: time::now(),
            works: None,
        };
        e.store.put_project(&project).unwrap();
        e.hub.change(Change::Project { project });
        let plan = AutoPlan {
            name: "Check".into(),
            project: "p".into(),
            text: "Check the change".into(),
            agent: AgentKind::Fake,
            model: None,
            effort: None,
            setting: Setting::AskMe,
            starts: Starts::Task { merged: false },
            first: None,
            catch_up: true,
            limit: AutoLimit::default(),
            pause_after: None,
            works: None,
            after_plan: None,
            posts: false,
        };
        e.auto.set(&e, None, plan, true).unwrap();
        e
    }

    fn pending() -> Task {
        let mut t: Task = serde_json::from_value(serde_json::json!({
            "id": "t", "project": "p", "chat": "c", "title": "test", "agent": "fake",
            "setting": "ask_me", "state": "answered", "since": "", "created": "", "seq": 0,
            "lines": {"files":0, "added":0, "removed":0}, "queue": [], "works": "copy"
        }))
        .unwrap();
        let mut q = task::message("Later".into(), vec![], When::AfterStep).unwrap();
        q.schedule = Some(Schedule {
            at: 1,
            review: false,
            revision: "saved".into(),
            after_plan: None,
        });
        t.queue.push(q);
        t
    }

    // Exercise only observations. No background tick, sleep or agent is needed.
    fn observe(e: &Engine, tasks: &[&Task]) -> usize {
        let snapshot = tasks
            .iter()
            .map(|t| (t.id.clone(), (**t).clone()))
            .collect();
        let mut s = lock(&e.auto.s);
        e.auto.tasks_ended(e, &mut s, &snapshot);
        s.all[0].queue.len()
    }

    #[tokio::test]
    async fn cancellation_does_not_hide_the_first_real_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let e = setup(tmp.path());
        let mut t = pending();
        lock(&e.extras).insert(t.id.clone(), store::Extra::default());
        assert_eq!(observe(&e, &[]), 0);
        assert_eq!(observe(&e, &[&t]), 0);
        t.queue.clear();
        assert_eq!(observe(&e, &[&t]), 0);
        t.seq = 1; // A setting changed before sending.
        assert_eq!(observe(&e, &[&t]), 0);
        t.seq = 3;
        t.since = time::now();
        lock(&e.extras).get_mut(&t.id).unwrap().turn = 1;
        assert_eq!(observe(&e, &[&t]), 1);
        assert_eq!(observe(&e, &[&t]), 1);
    }

    #[tokio::test]
    async fn a_first_answer_before_the_first_tick_counts_without_replaying_old_work() {
        let tmp = tempfile::tempdir().unwrap();
        let e = setup(tmp.path());
        let mut t = pending();
        let mut old = t.clone();
        old.id = "previous".into();
        old.chat = "previous".into();
        old.queue.clear();
        old.seq = 4;
        old.since = time::now();
        let finished = store::Extra {
            turn: 1,
            ..store::Extra::default()
        };
        e.store.put_task(&old, &finished).unwrap();
        e.store.put_task(&t, &store::Extra::default()).unwrap();
        drop(e);

        let e = Engine::open(tmp.path(), true).unwrap();
        assert!(e.hub.has_task(&old.id) && e.hub.has_task(&t.id));
        t.queue.clear();
        t.seq = 4;
        t.since = time::now();
        lock(&e.extras).get_mut(&t.id).unwrap().turn = 1;
        assert_eq!(observe(&e, &[&old, &t]), 1);
        assert_eq!(observe(&e, &[&old, &t]), 1);
        let s = lock(&e.auto.s);
        assert!(matches!(&s.all[0].queue[0].why, AutoWhy::Task { task, .. } if task == &t.id));
    }
}
