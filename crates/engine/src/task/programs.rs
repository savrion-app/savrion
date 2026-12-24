//! What an agent started and that goes on after its turn: which ones of this task run, and how to stop and start them.
//! `agents::kept` decides what goes on. They end when the user stops them, when the task is merged, put away, deleted or
//! moved to another folder, and with Savrion. After a restart none starts by itself.

use super::*;
use agents::{Kept, PATIENCE, Run, addresses, listens};
use std::sync::{Mutex, Weak};
use store::Recipe;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

/// A server that begins again by itself, as after a change of its settings, is back within this.
const AGAIN: Duration = Duration::from_millis(1500);
/// How often one that still starts is looked at.
const LOOK: Duration = Duration::from_millis(300);
/// Databases and the like listen here. A browser shows nothing of them.
const NO_PAGE: [u16; 9] = [1433, 1521, 3306, 5432, 5672, 6379, 9092, 11211, 27017];

/// What goes on, of every task. Only to look at: the task itself holds it.
pub type Serving = Mutex<HashMap<Id, Vec<(Program, Weak<Kept>)>>>;

pub(super) enum News {
    /// Something of this one can be different.
    Look(Id),
    Started(Id, Result<Arc<Kept>, String>),
}

/// What the window doesn't see of a `Program`, in the same order as `Task::programs`.
struct Mine {
    id: Id,
    ports: Vec<u16>,
    run: Option<Run>,
    live: Option<Arc<Kept>>,
    /// The user started it and it isn't there yet.
    starting: bool,
    /// The user started it, so it gets all the time it needs until it answers.
    patient: bool,
    /// Until when it may be without its address.
    until: Option<Instant>,
    /// Somebody tells when it ends.
    watched: bool,
}

impl Mine {
    fn new(id: Id, ports: Vec<u16>, run: Option<Run>, live: Option<Arc<Kept>>) -> Self {
        Self {
            id,
            ports,
            run,
            live,
            starting: false,
            patient: false,
            until: None,
            watched: false,
        }
    }
}

pub(super) struct Programs {
    mine: Vec<Mine>,
    to: UnboundedSender<News>,
    from: UnboundedReceiver<News>,
    /// What the agent said in this turn.
    said: Vec<String>,
    /// What the agent knows: which of them run.
    told: Vec<(String, bool)>,
}

/// After a restart nothing of it runs anymore. True: that is different from what was saved.
pub fn none_runs(task: &mut Task) -> bool {
    let mut changed = false;
    for p in task
        .programs
        .iter_mut()
        .filter(|p| p.state != ProgramState::Stopped)
    {
        (p.state, p.why, p.since) = (ProgramState::Stopped, None, time::now());
        changed = true;
    }
    changed
}

/// If something goes on that an agent started. Then the engine stays too.
pub fn any(serving: &Serving) -> bool {
    let alive = |(_, kept): &(Program, Weak<Kept>)| {
        kept.upgrade().is_some_and(|k| !k.programs().is_empty())
    };
    lock(serving).values().flatten().any(alive)
}

/// Their names, for who wants to end Savrion.
pub fn names(serving: &Serving) -> Vec<String> {
    let alive = |(_, kept): &&(Program, Weak<Kept>)| {
        kept.upgrade().is_some_and(|k| !k.programs().is_empty())
    };
    lock(serving)
        .values()
        .flatten()
        .filter(alive)
        .map(|(p, _)| p.name.clone())
        .collect()
}

/// The whole address with this port in a text, such as `http://localhost:8765/snake.html`.
fn link(text: &str, port: u16) -> Option<String> {
    let low = text.to_ascii_lowercase();
    for host in ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"] {
        for scheme in ["https", "http"] {
            let begin = format!("{scheme}://{host}:{port}");
            for (at, _) in low.match_indices(&begin) {
                let rest = text.get(at + begin.len()..)?;
                if rest.starts_with(|c: char| c.is_ascii_digit()) {
                    continue;
                }
                let ends =
                    |c: char| c.is_whitespace() || c.is_control() || "<>\"'`()[]{}|\\*".contains(c);
                let path = rest.split(ends).next().unwrap_or_default();
                let path = path.trim_end_matches(['.', ',', ';', ':', '!', '?']);
                let path = if path.starts_with(['/', '?', '#']) {
                    path
                } else {
                    "/"
                };
                // Nobody can open `0.0.0.0`.
                let host = if host == "0.0.0.0" { "localhost" } else { host };
                return Some(format!("{scheme}://{host}:{port}{path}"));
            }
        }
    }
    None
}

impl Programs {
    pub fn new(task: &mut Task, extra: &Extra) -> Self {
        none_runs(task);
        let (to, from) = unbounded_channel();
        let port = |p: &Program| {
            p.name
                .strip_prefix("localhost:")
                .and_then(|p| p.parse().ok())
        };
        let mine = task.programs.iter().map(|p| {
            let saved = extra.programs.iter().find(|r| r.id == p.id);
            let run = |r: &Recipe| Run {
                exe: r.exe.clone(),
                line: r.line.clone(),
                folder: r.folder.clone(),
                env: r.env.clone(),
            };
            let ports = saved.map_or_else(|| port(p).into_iter().collect(), |r| r.ports.clone());
            Mine::new(p.id.clone(), ports, saved.map(run), None)
        });
        Self {
            mine: mine.collect(),
            to,
            from,
            said: vec![],
            told: vec![],
        }
    }

    pub async fn hear(&mut self) -> News {
        match self.from.recv().await {
            Some(news) => news,
            None => std::future::pending().await,
        }
    }

    pub fn heard(&mut self, body: &Body) {
        match body {
            Body::TurnStarted {} => self.said.clear(),
            Body::Agent { text, .. } => self.said.push(text.clone()),
            _ => {}
        }
    }

    /// The agent that knew of them is gone.
    pub fn forgotten(&mut self) {
        self.told.clear();
    }

    pub fn live(&self) -> Vec<Arc<Kept>> {
        self.mine.iter().filter_map(|m| m.live.clone()).collect()
    }
}

impl Worker {
    fn program(&mut self, id: &Id) -> Option<(&mut Program, &mut Mine)> {
        let shown = self.task.programs.iter_mut().find(|p| p.id == *id)?;
        let mine = self.programs.mine.iter_mut().find(|m| m.id == *id)?;
        Some((shown, mine))
    }

    /// What it's called, and where to open it.
    fn called(&self, ports: &[u16], window: Option<&String>) -> (String, Option<String>) {
        let said = self.programs.said.join("\n");
        let named = addresses(&said).into_iter().find(|p| ports.contains(p));
        if let (Some(title), None) = (window, named) {
            let title = self.e.store.hidden(&self.task.chat, title.trim());
            return (
                if title.is_empty() {
                    "A window".into()
                } else {
                    title
                },
                None,
            );
        }
        let Some(port) = named.or_else(|| ports.iter().min().copied()) else {
            return ("A program".into(), None);
        };
        let plain = || (!NO_PAGE.contains(&port)).then(|| format!("http://localhost:{port}/"));
        (
            format!("localhost:{port}"),
            link(&said, port).or_else(plain),
        )
    }

    /// The turn is almost over, and these go on.
    pub(super) fn go_on_after(&mut self, programs: Vec<Arc<Kept>>) {
        for kept in programs {
            let serves = kept.serves();
            let ports = if serves.ports.is_empty() {
                kept.expects.clone()
            } else {
                serves.ports.clone()
            };
            let (name, address) = self.called(&ports, serves.window.as_ref());
            // Only one can listen there, so an older one with this address is over.
            let old: Vec<Id> = (self.task.programs.iter().zip(&self.programs.mine))
                .filter(|(p, m)| p.name == name || m.ports.iter().any(|p| ports.contains(p)))
                .filter(|(_, m)| m.live.as_ref().is_none_or(|l| l.serves().nothing()))
                .map(|(p, _)| p.id.clone())
                .collect();
            old.iter().for_each(|id| self.drop_program(id));
            let command = kept
                .run
                .as_ref()
                .map(|r| self.e.store.hidden(&self.task.chat, &r.short()));
            let (id, starts) = (time::new_id(), serves.nothing());
            let state = if starts {
                ProgramState::Starting
            } else {
                ProgramState::Running
            };
            let shown = Program {
                id: id.clone(),
                name,
                address,
                state,
                command,
                since: time::now(),
                why: None,
            };
            let mut mine = Mine::new(id.clone(), ports, kept.run.clone(), Some(kept));
            mine.until = starts.then(|| Instant::now() + PATIENCE);
            self.task.programs.push(shown);
            self.programs.mine.push(mine);
            self.watch(&id);
        }
        self.programs_changed();
    }

    fn drop_program(&mut self, id: &Id) {
        self.task.programs.retain(|p| p.id != *id);
        self.programs.mine.retain(|m| m.id != *id);
    }

    /// Says it as soon as this one can be different.
    fn watch(&mut self, id: &Id) {
        let to = self.programs.to.clone();
        let Some((shown, mine)) = self.program(id) else {
            return;
        };
        let Some(live) = mine.live.as_ref().filter(|_| !mine.watched) else {
            return;
        };
        let id = id.clone();
        if shown.state == ProgramState::Starting {
            tokio::spawn(async move {
                tokio::time::sleep(LOOK).await;
                let _ = to.send(News::Look(id));
            });
        } else {
            let all = Arc::downgrade(live);
            live.when_one_ends(move || {
                if all.upgrade().is_some_and(|k| !k.programs().is_empty()) {
                    std::thread::sleep(AGAIN);
                }
                let _ = to.send(News::Look(id));
            });
        }
        mine.watched = true;
    }

    pub(super) fn program_news(&mut self, news: News) {
        let id = match news {
            News::Look(id) => {
                if let Some((_, mine)) = self.program(&id) {
                    mine.watched = false;
                }
                id
            }
            News::Started(id, started) => {
                // Stopped or taken off the list in the meantime: dropping it ends it.
                let Some((shown, mine)) = self.program(&id).filter(|(_, m)| m.starting) else {
                    return;
                };
                mine.starting = false;
                match started {
                    Ok(live) => mine.live = Some(live),
                    Err(why) => {
                        (shown.state, shown.why, shown.since) =
                            (ProgramState::Stopped, Some(why), time::now());
                        return self.programs_changed();
                    }
                }
                id
            }
        };
        if self.look_at(&id) {
            self.programs_changed();
        }
        self.watch(&id);
    }

    /// True: it's different from what is shown.
    fn look_at(&mut self, id: &Id) -> bool {
        let (e, chat) = (self.e.clone(), self.task.chat.clone());
        let Some((shown, mine)) = self.program(id) else {
            return false;
        };
        let before = (shown.state, shown.why.clone());
        match &mine.live {
            Some(live) => {
                let serves = live.serves();
                let patience = mine.until.unwrap_or_else(|| Instant::now() + PATIENCE);
                if !serves.nothing() {
                    (mine.until, mine.patient) = (None, false);
                    (shown.state, shown.why) = (ProgramState::Running, None);
                    // After a new start it can have taken another one.
                    if !serves.ports.is_empty()
                        && !mine.ports.iter().any(|p| serves.ports.contains(p))
                    {
                        let port = serves.ports[0];
                        mine.ports = serves.ports;
                        shown.name = format!("localhost:{port}");
                        shown.address = Some(format!("http://localhost:{port}/"));
                    }
                } else if live.programs().is_empty() {
                    let line = live.last_line().map(|l| e.store.hidden(&chat, &l));
                    (shown.state, shown.why) = (ProgramState::Stopped, line);
                    (mine.live, mine.until, mine.patient) = (None, None, false);
                } else if mine.patient {
                    shown.state = ProgramState::Starting;
                } else if Instant::now() < patience {
                    (shown.state, mine.until) = (ProgramState::Starting, Some(patience));
                } else {
                    let live = mine.live.take();
                    mine.until = None;
                    tokio::task::spawn_blocking(move || drop(live));
                    let why = format!(
                        "Nothing was there for {} seconds, so it was ended.",
                        PATIENCE.as_secs()
                    );
                    (shown.state, shown.why) = (ProgramState::Stopped, Some(why));
                }
            }
            None if mine.starting => {}
            None => {
                let other = mine.ports.iter().any(|p| listens(*p));
                if other != (shown.state == ProgramState::Other) {
                    shown.state = if other {
                        ProgramState::Other
                    } else {
                        ProgramState::Stopped
                    };
                }
            }
        }
        if before.0 != shown.state {
            shown.since = time::now();
        }
        before != (shown.state, shown.why.clone())
    }

    /// The user looks at this chat.
    pub(super) fn look_at_programs(&mut self) -> Reply {
        let ids: Vec<Id> = self.task.programs.iter().map(|p| p.id.clone()).collect();
        if ids.iter().filter(|id| self.look_at(id)).count() > 0 {
            self.programs_changed();
        }
        ids.iter().for_each(|id| self.watch(id));
        Reply::Done
    }

    /// The agent is done. A link in its answer that leads nowhere is worse than no link, so that is said.
    pub(super) fn dead_links(&mut self) {
        let named = self
            .programs
            .said
            .last()
            .map(|s| addresses(s))
            .unwrap_or_default();
        // Those that were only named, in an earlier answer.
        let old: Vec<Id> = (self.task.programs.iter().zip(&self.programs.mine))
            .filter(|(_, m)| m.run.is_none() && m.live.is_none())
            .filter(|(_, m)| !m.ports.iter().any(|p| named.contains(p) && !listens(*p)))
            .map(|(p, _)| p.id.clone())
            .collect();
        old.iter().for_each(|id| self.drop_program(id));
        let before = self.task.programs.len();
        for port in named {
            if self.programs.mine.iter().any(|m| m.ports.contains(&port)) || listens(port) {
                continue;
            }
            let (id, (name, address)) = (time::new_id(), self.called(&[port], None));
            let state = ProgramState::Stopped;
            let shown = Program {
                id: id.clone(),
                name,
                address,
                state,
                command: None,
                since: time::now(),
                why: None,
            };
            self.task.programs.push(shown);
            self.programs
                .mine
                .push(Mine::new(id, vec![port], None, None));
        }
        if !old.is_empty() || self.task.programs.len() != before {
            self.programs_changed();
        }
        self.programs.told = self.which_run();
    }

    /// Saves and shows them.
    fn programs_changed(&mut self) {
        // A value of `.env` is never saved. Then Savrion can only start it again until it closes.
        let hides = |text: &str| self.e.store.hidden(&self.task.chat, text) != text;
        let recipe = |m: &Mine| {
            let r = m.run.as_ref()?;
            let secret = hides(&r.line) || r.env.iter().any(|(_, v)| hides(v));
            (!secret).then(|| Recipe {
                id: m.id.clone(),
                ports: m.ports.clone(),
                exe: r.exe.clone(),
                line: r.line.clone(),
                folder: r.folder.clone(),
                env: r.env.clone(),
            })
        };
        self.extra.programs = self.programs.mine.iter().filter_map(recipe).collect();
        let both = self.task.programs.iter().zip(&self.programs.mine);
        let live = |(p, m): (&Program, &Mine)| Some((p.clone(), Arc::downgrade(m.live.as_ref()?)));
        let live: Vec<_> = both.filter_map(live).collect();
        match live.is_empty() {
            true => lock(&self.e.serving).remove(&self.task.id),
            false => lock(&self.e.serving).insert(self.task.id.clone(), live),
        };
        let _ = self.publish();
    }

    // ---------- what the user wants

    pub(super) fn start_program(&mut self, id: &Id) -> Result<Reply, Problem> {
        if self.task.state == TaskState::Merging {
            let text = "This task is being merged. Press Undo first, or wait until it's done.";
            return Err(problem(text, None));
        }
        let (copy, top) = (self.task.works == WorksIn::Copy, self.extra.copy.clone());
        let engine = self.e.clone();
        let to = self.programs.to.clone();
        let Some((shown, mine)) = self.program(id) else {
            return Err(off_the_list());
        };
        if mine.live.is_some() || mine.starting {
            return Ok(Reply::Done);
        }
        let Some(run) = mine.run.clone() else {
            let text = "Savrion doesn't know how this was started. Ask the agent to start it.";
            return Err(problem(text, None));
        };
        if !run.folder.is_dir() {
            let folder = Some(run.folder.display().to_string());
            return Err(problem(
                "The folder that it ran in isn't there anymore.",
                folder,
            ));
        }
        (mine.starting, mine.patient, mine.until) = (true, true, None);
        (shown.state, shown.why, shown.since) = (ProgramState::Starting, None, time::now());
        let (id, ports, name) = (id.clone(), mine.ports.clone(), shown.name.clone());
        tokio::spawn(async move {
            // One that was stopped just now can still be on its way out.
            let until = Instant::now() + Duration::from_secs(3);
            let taken = || ports.iter().any(|p| listens(*p));
            while taken() && Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if taken() {
                let why = format!("Another program uses {name} now. Close that one first.");
                return drop(to.send(News::Started(id, Err(why))));
            }
            let mut env: Vec<(String, String)> =
                ready::COPIES.map(|(k, v)| (k.into(), v.into())).into();
            let folder = if run.folder.is_dir() {
                &run.folder
            } else {
                &top
            };
            let check = folder.clone();
            if copy
                || !tokio::task::spawn_blocking(move || engine.git.programs_allowed(&check))
                    .await
                    .unwrap_or(false)
            {
                env.extend(agents::git_guard(folder, false).await);
            }
            let started =
                agents::start_again(&run, &ports, &top, &env).map_err(|e| agents::cannot(&e));
            let _ = to.send(News::Started(id, started));
        });
        self.programs_changed();
        Ok(Reply::Done)
    }

    /// Takes it from the task. The caller ends it.
    fn take_program(&mut self, id: &Id) -> Option<Arc<Kept>> {
        let (shown, mine) = self.program(id)?;
        let (live, starts) = (mine.live.take(), mine.starting);
        (mine.starting, mine.patient, mine.until) = (false, false, None);
        if live.is_some() || starts {
            (shown.state, shown.why, shown.since) = (ProgramState::Stopped, None, time::now());
        }
        if let Some(program) = live.clone() {
            self.tell(In::Ends { program });
        }
        live
    }

    /// `forget`: it goes off the list too.
    pub(super) fn stop_program(&mut self, id: &Id, forget: bool, to: Asker) {
        if self.program(id).is_none() {
            return to.reply(if forget {
                Ok(Reply::Done)
            } else {
                Err(off_the_list())
            });
        }
        let live = self.take_program(id);
        if forget {
            self.drop_program(id);
        }
        self.programs_changed();
        let agent = self.agent.is_some() && self.task.agent == protocol::AgentKind::Claude;
        tokio::spawn(async move {
            if let Some(live) = live {
                end(live, agent).await;
            }
            to.reply(Ok(Reply::Done));
        });
    }

    /// The task is merged, put away, deleted or goes to another folder. What comes after this with `work_alone` waits
    /// until they're gone.
    pub(super) fn end_programs(&mut self) {
        let ids: Vec<Id> = self.task.programs.iter().map(|p| p.id.clone()).collect();
        let before = self.task.programs.clone();
        let live: Vec<_> = ids.iter().filter_map(|id| self.take_program(id)).collect();
        if before != self.task.programs {
            self.programs_changed();
        }
        if live.is_empty() {
            return;
        }
        let (agent, leaving) = (
            self.agent.is_some() && self.task.agent == protocol::AgentKind::Claude,
            self.leaving.clone(),
        );
        leaving.send_modify(|n| *n += 1);
        tokio::spawn(async move {
            for one in live {
                end(one, agent).await;
            }
            leaving.send_modify(|n| *n -= 1);
        });
    }

    /// Another folder: how they were started is about the old one.
    pub(super) fn no_programs(&mut self) {
        self.end_programs();
        self.task.programs.clear();
        self.programs.mine.clear();
        self.extra.programs.clear();
    }

    // ---------- what the agent hears

    fn which_run(&self) -> Vec<(String, bool)> {
        let both = self.task.programs.iter().zip(&self.programs.mine);
        both.filter(|(_, m)| m.run.is_some() || m.live.is_some())
            .map(|(p, m)| (p.name.clone(), m.live.is_some()))
            .collect()
    }

    /// With the next message: what is different from what it knows.
    pub(super) fn tell_programs(&mut self) {
        let now = self.which_run();
        let told = std::mem::replace(&mut self.programs.told, now.clone());
        let knew = |name: &String| told.iter().find(|(n, _)| n == name).map(|(_, runs)| *runs);
        let mut words = vec![];
        for (name, runs) in &now {
            match (knew(name), runs) {
                (None | Some(false), true) => {
                    words.push(format!("{name}, which you started in this chat, runs."))
                }
                (Some(true), false) => words.push(format!("{name} doesn't run anymore.")),
                _ => {}
            }
        }
        if !words.is_empty() {
            self.tell_next(format!(
                "About the programs of this chat: {}",
                words.join(" ")
            ));
        }
    }
}

fn off_the_list() -> Problem {
    problem("This isn't in the list anymore.", None)
}

/// Claude hears first that this was meant, and ends it itself. Else it would begin to look why its program ended.
async fn end(live: Arc<Kept>, claude: bool) {
    let begun = std::time::Instant::now();
    while claude && begun.elapsed() < Duration::from_secs(1) && !live.programs().is_empty() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let _ = tokio::task::spawn_blocking(move || live.end()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn what_an_agent_hears_of_a_program_begins_with_our_words() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut w, _orders, _says) = crate::task::tests::worker(tmp.path());
        w.task.programs.push(Program {
            id: "a".into(),
            name: "/hello".into(),
            address: None,
            state: ProgramState::Running,
            command: None,
            since: time::now(),
            why: None,
        });
        w.programs
            .mine
            .push(Mine::new("a".into(), vec![], Some(Run::default()), None));
        w.programs.told = vec![("/hello".into(), true)];
        w.tell_programs();
        let words = w.renewed.unwrap();
        assert_eq!(
            words,
            "About the programs of this chat: /hello doesn't run anymore."
        );
    }

    #[test]
    fn the_link_of_the_answer_is_opened() {
        let text = "Play [it](http://localhost:8765/snake.html?a=1), or see **https://127.0.0.1:3000**. Not http://0.0.0.0:80801 \
                    but http://0.0.0.0:8080.";
        let of = |port| link(text, port);
        assert_eq!(
            of(8765).as_deref(),
            Some("http://localhost:8765/snake.html?a=1")
        );
        assert_eq!(of(3000).as_deref(), Some("https://127.0.0.1:3000/"));
        assert_eq!(of(8080).as_deref(), Some("http://localhost:8080/"));
        assert_eq!(of(876), None);
    }
}
