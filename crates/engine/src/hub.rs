//! What exists, and the windows that look at it.

use crate::frame;
use protocol::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::AsyncWrite;
use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until, timeout};

const BATCH: Duration = Duration::from_millis(16);
/// A window that takes nothing for this long is cut off. It connects again and starts fresh.
const STUCK: Duration = Duration::from_secs(10);

/// One broken task must not take the others along, so a lock survives a panic.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub struct Hub(Mutex<State>, Notify);

#[cfg(test)]
type Meanwhile = Box<dyn FnOnce(&Hub)>;

#[cfg(test)]
thread_local! {
    /// Runs once, right after the next `task` on this thread let go of the lock: what another thread could do then.
    pub static AFTER_READ: std::cell::RefCell<Option<Meanwhile>> = const { std::cell::RefCell::new(None) };
}

#[derive(Default)]
struct State {
    projects: BTreeMap<Id, Project>,
    tasks: BTreeMap<Id, Task>,
    agents: Vec<AgentInfo>,
    looking: bool,
    /// The models of OpenRouter that the user can choose, in the menu of each agent that can use them.
    more: Vec<Model>,
    terms: BTreeMap<Id, TermInfo>,
    skills: Vec<SkillList>,
    git: Option<Problem>,
    waits: Vec<Wait>,
    clashes: Vec<TaskClash>,
    autos: BTreeMap<Id, Automation>,
    allowed: Vec<AllowRule>,
    caps: Vec<Cap>,
    /// Text that is being written now, for windows that connect halfway.
    live: Vec<Live>,
    /// What the agent thinks the user says next, by task.
    suggested: BTreeMap<Id, String>,
    windows: Vec<Arc<Window>>,
}

struct Live {
    task: Id,
    chat: Id,
    id: Id,
    kind: DeltaKind,
    text: String,
}

impl Hub {
    pub fn add_window(&self, window: &Arc<Window>) {
        let mut s = lock(&self.0);
        let snapshot = World {
            projects: s.projects.values().cloned().collect(),
            tasks: s.tasks.values().cloned().collect(),
            agents: s.agents.clone(),
            looking: s.looking,
            allowed: s.allowed.clone(),
            caps: s.caps.clone(),
            terms: s.terms.values().cloned().collect(),
            autos: s.autos.values().cloned().collect(),
            skills: s.skills.clone(),
            git: s.git.clone(),
            waits: s.waits.clone(),
            clashes: s.clashes.clone(),
            once: true,
        };
        window.send(&Push::Snapshot { snapshot });
        for l in &s.live {
            let (task, chat, id) = (l.task.clone(), l.chat.clone(), l.id.clone());
            window.change(Change::Delta {
                task,
                chat,
                id,
                kind: l.kind,
                add: l.text.clone(),
            });
        }
        for (task, text) in &s.suggested {
            let (task, text) = (task.clone(), text.clone());
            window.change(Change::Suggested { task, text });
        }
        s.windows.push(window.clone());
    }

    /// Only the newest window receives the request. Return it so the reply can be matched.
    pub fn one_window(&self, push: &Push) -> Option<Arc<Window>> {
        let window = lock(&self.0).windows.last().cloned();
        window.inspect(|w| w.send(push))
    }

    pub fn remove_window(&self, window: &Arc<Window>) {
        lock(&self.0).windows.retain(|w| !Arc::ptr_eq(w, window));
    }

    /// Remembers it and tells every window.
    pub fn change(&self, change: Change) {
        self.change_locked(&mut lock(&self.0), change);
    }

    /// Only creation, import and reload may add tasks. A worker can finish a file
    /// count after TaskGone. Check and publish under the same lock as removal.
    pub fn update_task(&self, task: Task) {
        let mut s = lock(&self.0);
        if s.tasks.contains_key(&task.id) {
            self.change_locked(&mut s, Change::Task { task });
        }
    }

    /// Changes a task in place and tells every window, for what isn't its worker. A copy changed outside the lock and
    /// given to `update_task` could take back what changed meanwhile, as a number from `set_seq`. None: it's gone.
    pub fn edit_task(&self, id: &str, edit: impl FnOnce(&mut Task)) -> Option<Task> {
        let mut s = lock(&self.0);
        let mut task = s.tasks.get(id)?.clone();
        edit(&mut task);
        self.change_locked(&mut s, Change::Task { task: task.clone() });
        Some(task)
    }

    /// The number of the last event of a task, as its chat file says. Only that changes, so a newer state of the task
    /// that a worker published meanwhile stays.
    pub fn set_seq(&self, id: &str, seq: u64) {
        let mut s = lock(&self.0);
        let Some(task) = s.tasks.get(id).filter(|t| t.seq != seq).cloned() else {
            return;
        };
        self.change_locked(
            &mut s,
            Change::Task {
                task: Task { seq, ..task },
            },
        );
    }

    fn change_locked(&self, s: &mut State, mut change: Change) {
        if let Change::Agents { agents } = &mut change {
            crate::connect::add_models(agents, &s.more);
        }
        match &change {
            Change::Project { project } => {
                s.projects.insert(project.id.clone(), project.clone());
            }
            Change::ProjectGone { id } => {
                s.projects.remove(id);
            }
            Change::Task { task } => {
                s.tasks.insert(task.id.clone(), task.clone());
                self.1.notify_one();
            }
            Change::TaskGone { id } => {
                s.tasks.remove(id);
                s.live.retain(|l| l.task != *id);
                s.suggested.remove(id);
                self.1.notify_one();
            }
            Change::Auto { auto } => {
                s.autos.insert(auto.id.clone(), auto.clone());
            }
            Change::AutoGone { id } => {
                s.autos.remove(id);
            }
            Change::Skills { list } => {
                // Compare under the existing lock without copying every earlier list.
                if s.skills.contains(list) {
                    return;
                }
                s.skills
                    .retain(|l| l.project != list.project || l.agent != list.agent);
                s.skills.push(list.clone());
            }
            Change::Git { problem } => s.git = problem.clone(),
            Change::Waits { waits } => s.waits = waits.clone(),
            Change::Clashes { clashes } => s.clashes = clashes.clone(),
            Change::Agents { agents } => s.agents = agents.clone(),
            Change::Looking { on } if s.looking == *on => return,
            Change::Looking { on } => s.looking = *on,
            Change::Allowed { allowed } => s.allowed = allowed.clone(),
            Change::Caps { caps } => s.caps = caps.clone(),
            // Only for the windows that are open now. A new one asks with `task.files`. Folders and the output of a
            // terminal don't come here: they go only to the windows that asked for them.
            Change::TaskFiles { task, .. } if !s.tasks.contains_key(task) => return,
            Change::TaskFiles { .. }
            | Change::AgentsNew { .. }
            | Change::Cloning { .. }
            | Change::Tree { .. }
            | Change::FileAt { .. }
            | Change::GitHub { .. }
            | Change::GitHubSignIn { .. }
            | Change::AgentSignIn { .. }
            | Change::PlugSignIn { .. }
            | Change::TermOutput { .. } => {}
            Change::Term { term } => {
                s.terms.insert(term.id.clone(), term.clone());
            }
            Change::TermGone { id } => {
                s.terms.remove(id);
            }
            Change::Event { event } => {
                if let Some(task) = s.tasks.get_mut(&event.task) {
                    task.seq = event.seq;
                }
                if matches!(
                    event.body,
                    Body::User { .. } | Body::TurnStarted {} | Body::Back { .. }
                ) {
                    s.suggested.remove(&event.task);
                }
                match &event.body {
                    Body::Agent { id, .. } | Body::Thinking { id, .. } => {
                        s.live.retain(|l| l.chat != event.chat || l.id != *id)
                    }
                    Body::StepDone { step, .. }
                    | Body::CheckDone { step, .. }
                    | Body::SetupDone { step, .. } => {
                        s.live.retain(|l| l.chat != event.chat || l.id != step.id)
                    }
                    Body::TurnDone { .. } | Body::TurnStopped { .. } | Body::TurnFailed { .. } => {
                        s.live.retain(|l| l.chat != event.chat)
                    }
                    _ => {}
                }
            }
            Change::Delta {
                task,
                chat,
                id,
                kind,
                add,
            } => {
                match s
                    .live
                    .iter_mut()
                    .find(|l| l.chat == *chat && l.id == *id && l.kind == *kind)
                {
                    Some(l) => l.text.push_str(add),
                    None => {
                        let (task, chat, id) = (task.clone(), chat.clone(), id.clone());
                        s.live.push(Live {
                            task,
                            chat,
                            id,
                            kind: *kind,
                            text: add.clone(),
                        });
                    }
                }
            }
            Change::Suggested { task, text } => {
                s.suggested.insert(task.clone(), text.clone());
            }
            // New changes that aren't kept yet. Whoever builds one puts an arm for it above.
            #[allow(unreachable_patterns)]
            _ => {}
        }
        for w in &s.windows {
            w.change(change.clone());
        }
    }

    pub fn project(&self, id: &str) -> Option<Project> {
        lock(&self.0).projects.get(id).cloned()
    }

    pub fn has_project(&self, id: &str) -> bool {
        lock(&self.0).projects.contains_key(id)
    }

    pub fn projects(&self) -> Vec<Project> {
        lock(&self.0).projects.values().cloned().collect()
    }

    /// Why there is no Git to work with.
    pub fn git(&self) -> Option<Problem> {
        lock(&self.0).git.clone()
    }

    pub fn task(&self, id: &str) -> Option<Task> {
        let task = lock(&self.0).tasks.get(id).cloned();
        #[cfg(test)]
        if let Some(meanwhile) = AFTER_READ.with(|m| m.borrow_mut().take()) {
            meanwhile(self);
        }
        task
    }

    pub fn has_task(&self, id: &str) -> bool {
        lock(&self.0).tasks.contains_key(id)
    }

    pub fn tasks(&self) -> Vec<Task> {
        lock(&self.0).tasks.values().cloned().collect()
    }

    /// Only the tasks that are wanted. For what looks now and then: copying thousands of old tasks each time costs.
    pub fn tasks_where(&self, wanted: impl Fn(&Task) -> bool) -> Vec<Task> {
        lock(&self.0)
            .tasks
            .values()
            .filter(|t| wanted(t))
            .cloned()
            .collect()
    }

    pub fn any_task(&self, wanted: impl Fn(&Task) -> bool) -> bool {
        lock(&self.0).tasks.values().any(wanted)
    }

    /// Capture the startup baseline without cloning chat details or queued messages.
    pub fn task_states(
        &self,
        include: impl Fn(&Task) -> bool,
    ) -> std::collections::HashMap<Id, TaskState> {
        let hub = lock(&self.0);
        let mut states = std::collections::HashMap::with_capacity(hub.tasks.len());
        for t in hub.tasks.values().filter(|t| include(t)) {
            states.insert(t.id.clone(), t.state);
        }
        states
    }

    /// Waits until a task changed. For one listener: the loop of the automations.
    pub async fn tasks_changed(&self) {
        self.1.notified().await
    }

    pub fn task_of_chat(&self, chat: &str) -> Option<Id> {
        lock(&self.0)
            .tasks
            .values()
            .find(|t| t.chat == chat)
            .map(|t| t.id.clone())
    }

    /// The task that this number of a window started, also a deleted one. The oldest: a branch of an older Savrion kept
    /// the number of its task.
    pub fn task_of_send(&self, send: &str) -> Option<Task> {
        lock(&self.0)
            .tasks
            .values()
            .filter(|t| t.send.as_deref() == Some(send))
            .min_by(|a, b| a.created.cmp(&b.created))
            .cloned()
    }

    pub fn has_chat(&self, chat: &str) -> bool {
        lock(&self.0).tasks.values().any(|t| t.chat == chat)
    }

    /// The tasks in the 10 seconds before their merge, if no window is left that could still press Undo.
    pub fn merges_nobody_sees(&self) -> Vec<Id> {
        let s = lock(&self.0);
        let waits = |t: &&Task| t.merge.as_ref().is_some_and(|m| !m.started);
        if s.windows.is_empty() {
            s.tasks
                .values()
                .filter(waits)
                .map(|t| t.id.clone())
                .collect()
        } else {
            vec![]
        }
    }

    pub fn has_window(&self, window: &Arc<Window>) -> bool {
        lock(&self.0).windows.iter().any(|w| Arc::ptr_eq(w, window))
    }

    pub fn watched(&self) -> bool {
        !lock(&self.0).windows.is_empty()
    }

    pub fn tasks_of(&self, project: &str) -> Vec<Task> {
        lock(&self.0)
            .tasks
            .values()
            .filter(|t| t.project == project)
            .cloned()
            .collect()
    }

    pub fn waits(t: &Task) -> bool {
        t.deleted.is_none()
            && (t.moving.is_some()
                || t.goes_on.as_ref().is_some_and(|g| g.at.is_some())
                || t.queue.iter().any(|q| {
                    q.until.is_some()
                        || q.offline == Some(true)
                        || q.schedule.as_ref().is_some_and(|s| !s.review)
                }))
    }

    /// Tasks with something to do at a time of their own. See `Engine::wake`.
    pub fn waiting(&self) -> Vec<Id> {
        lock(&self.0)
            .tasks
            .values()
            .filter(|t| Self::waits(t))
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn deleted(&self) -> Vec<Task> {
        lock(&self.0)
            .tasks
            .values()
            .filter(|t| t.deleted.is_some())
            .cloned()
            .collect()
    }

    /// The title of a task that would lose something if the engine ended now.
    pub fn working(&self) -> Option<String> {
        lock(&self.0)
            .tasks
            .values()
            .find(|t| busy(t.state) || runs(t))
            .map(|t| t.title.clone())
    }

    /// The title of a task in which this agent does something now.
    pub fn works_with(&self, agent: AgentKind) -> Option<String> {
        lock(&self.0)
            .tasks
            .values()
            .find(|t| t.agent == agent && (busy(t.state) || t.subagents > 0))
            .map(|t| t.title.clone())
    }

    /// The tasks that work, and those with something that waits for its moment.
    pub fn calm(&self) -> Calm {
        let s = lock(&self.0);
        let (mut works, mut waits) = (vec![], vec![]);
        for t in s.tasks.values().filter(|t| t.deleted.is_none()) {
            if busy(t.state) || runs(t) {
                works.push(t.title.clone());
            } else if !t.queue.is_empty()
                || t.moving.is_some()
                || t.goes_on.as_ref().is_some_and(|g| g.at.is_some())
            {
                waits.push(t.title.clone());
            }
        }
        Calm {
            works,
            waits,
            ..Calm::default()
        }
    }

    pub fn caps(&self) -> Vec<Cap> {
        lock(&self.0).caps.clone()
    }

    pub fn agents(&self) -> Vec<AgentInfo> {
        lock(&self.0).agents.clone()
    }

    /// Two turns can finish together. Apply just their own changes to the
    /// latest list, without letting one publish a snapshot from before the other.
    pub fn update_agents(&self, edit: impl FnOnce(&mut [AgentInfo]) -> bool) -> Vec<AgentInfo> {
        let mut s = lock(&self.0);
        let mut agents = s.agents.clone();
        if edit(&mut agents) {
            self.change_locked(
                &mut s,
                Change::Agents {
                    agents: agents.clone(),
                },
            );
        }
        agents
    }

    /// Reconcile and publish under one lock. The caller replies with this same list.
    pub fn checked_agents(&self, before: &[AgentInfo], checked: &mut [AgentInfo]) {
        let mut s = lock(&self.0);
        for agent in checked.iter_mut() {
            crate::known::reconcile_limits(agent, before, &s.agents);
        }
        crate::connect::add_models(checked, &s.more);
        self.change_locked(
            &mut s,
            Change::Agents {
                agents: checked.to_vec(),
            },
        );
    }

    pub fn more_models(&self, models: Vec<Model>) {
        let mut s = lock(&self.0);
        if s.more != models {
            s.more = models;
            let agents = s.agents.clone();
            self.change_locked(&mut s, Change::Agents { agents });
        }
    }

    /// No window looks and nothing works, so the engine can go.
    pub fn idle(&self) -> bool {
        let s = lock(&self.0);
        s.windows.is_empty() && !s.tasks.values().any(|t| busy(t.state) || runs(t))
    }
}

/// Commands of the user run in its copy, or wait for the agent.
fn runs(t: &Task) -> bool {
    t.running_checks.is_some() || t.setup.as_ref().is_some_and(|s| s.running || s.waits)
}

/// Something of this task would be lost if the engine ended now.
pub fn busy(state: TaskState) -> bool {
    use TaskState::*;
    matches!(state, Starting | Working | Question | Merging)
}

/// One connection. Adding to it never waits, so a slow window never slows an agent.
#[derive(Default)]
pub struct Window {
    out: Mutex<Waiting>,
    wake: Notify,
}

#[derive(Default)]
struct Waiting {
    /// Replies and the first snapshot. They don't wait for the next batch.
    direct: Vec<Vec<u8>>,
    changes: Vec<Change>,
    /// Page requests that need the working folder in the pending task update.
    after_changes: Vec<Vec<u8>>,
    closed: bool,
}

impl Window {
    pub fn send(&self, push: &Push) {
        let mut json = serde_json::to_vec(push).unwrap_or_default();
        if json.len() > MAX_FRAME
            && let Push::Reply { id, .. } = push
        {
            let result = Outcome::Err(crate::problem("This is too large to show.", None));
            json = serde_json::to_vec(&Push::Reply { id: *id, result }).unwrap_or_default();
        }
        let mut out = lock(&self.out);
        // A direct request would overtake the task's first folder update.
        // Keep the normal batch intact and send the request just after it.
        if let Push::Page { task, project, .. } = push
            && project.is_empty()
            && out.changes.iter().any(|change| {
                matches!(change, Change::Task { task: t } if &t.id == task && t.folder.is_some())
            })
        {
            out.after_changes.push(json);
        } else {
            out.direct.push(json);
        }
        drop(out);
        self.wake.notify_one();
    }

    /// Takes out changes that wait and are old now.
    pub fn forget(&self, old: impl Fn(&Change) -> bool) {
        lock(&self.out).changes.retain(|c| !old(c));
    }

    /// Only the newest state of a task is worth sending, and pieces of one text become one piece.
    pub fn change(&self, change: Change) {
        let mut out = lock(&self.out);
        match &change {
            Change::Task { task } => out
                .changes
                .retain(|c| !matches!(c, Change::Task { task: old } if old.id == task.id)),
            Change::Delta {
                chat,
                id,
                kind,
                add,
                ..
            } => {
                let last = out.changes.iter_mut().rev().find_map(|c| match c {
                    Change::Delta {
                        chat: c,
                        id,
                        kind,
                        add,
                        ..
                    } if c == chat => Some(Some((id, kind, add))),
                    Change::Event { event } if event.chat == *chat => Some(None),
                    _ => None,
                });
                if let Some(Some((last, k, text))) = last
                    && last == id
                    && k == kind
                {
                    text.push_str(add);
                    return;
                }
            }
            _ => {}
        }
        out.changes.push(change);
        drop(out);
        self.wake.notify_one();
    }

    /// The last messages still go out.
    pub fn close(&self) {
        lock(&self.out).closed = true;
        self.wake.notify_one();
    }

    /// Runs until the window is closed or takes nothing anymore.
    pub async fn write(&self, mut to: impl AsyncWrite + Unpin) {
        let mut next = Instant::now();
        loop {
            let (direct, changes, after, waiting, closed) = {
                let mut out = lock(&self.out);
                let due = Instant::now() >= next;
                let (changes, after) = if due {
                    (
                        std::mem::take(&mut out.changes),
                        std::mem::take(&mut out.after_changes),
                    )
                } else {
                    (vec![], vec![])
                };
                (
                    std::mem::take(&mut out.direct),
                    changes,
                    after,
                    !out.changes.is_empty() || !out.after_changes.is_empty(),
                    out.closed,
                )
            };
            if direct.is_empty() && changes.is_empty() && after.is_empty() {
                match (closed, waiting) {
                    (true, _) => return,
                    (_, true) => {
                        tokio::select! { _ = sleep_until(next) => {}, _ = self.wake.notified() => {} }
                    }
                    (_, false) => self.wake.notified().await,
                }
                continue;
            }
            let mut frames = direct;
            if !changes.is_empty() {
                next = Instant::now() + BATCH;
                frames.push(serde_json::to_vec(&Push::Changes { changes }).unwrap_or_default());
            }
            frames.extend(after);
            for json in frames {
                if !matches!(
                    timeout(STUCK, frame::write(&mut to, &json)).await,
                    Ok(Ok(()))
                ) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn startup_project() -> Project {
        Project {
            id: "shop".into(),
            name: "Example storefront".into(),
            folder: "/example/projects/storefront".into(),
            base: Some("main".into()),
            tasks: 5000,
            used: "2026-12-14T13:19:08.120Z".into(),
            works: Some(WorksIn::Folder),
        }
    }

    #[test]
    fn project_membership_tracks_removal_and_return() {
        let hub = Hub::default();
        for _ in 0..2 {
            assert!(!hub.has_project("shop"));
            hub.change(Change::Project {
                project: startup_project(),
            });
            assert!(hub.has_project("shop"));
            assert!(!hub.has_project("other"));
            hub.change(Change::ProjectGone { id: "shop".into() });
            assert!(!hub.has_project("shop"));
        }
    }

    #[test]
    fn startup_skills_only_publish_changed_lists_per_project_and_agent() {
        let hub = Hub::default();
        let w = connected(&hub);
        let list = |project: &str, agent, about: Option<&str>| SkillList {
            project: project.into(),
            agent,
            skills: about
                .into_iter()
                .map(|text| Skill {
                    name: "check".into(),
                    about: text.into(),
                })
                .collect(),
        };
        let original = list("shop", AgentKind::Codex, Some("Check"));
        let other = list("tools", AgentKind::Codex, Some("Check"));
        let claude = list("shop", AgentKind::Claude, Some("Check"));
        let changed = list("shop", AgentKind::Codex, Some("Check again"));
        let empty = list("shop", AgentKind::Codex, None);
        let updates = [&original, &other, &claude, &changed, &empty];
        for entry in updates {
            for _ in 0..2 {
                hub.change(Change::Skills {
                    list: entry.clone(),
                });
            }
        }
        let expected = updates.map(|entry| Change::Skills {
            list: entry.clone(),
        });
        assert_eq!(lock(&w.out).changes, expected);
        // An empty update must clear an earlier list, including in the next window.
        let late = connected(&hub);
        let snapshot: Push = serde_json::from_slice(&lock(&late.out).direct[0]).unwrap();
        let Push::Snapshot { snapshot } = snapshot else {
            panic!("expected a snapshot")
        };
        assert_eq!(snapshot.skills, [other, claude, empty]);
    }

    fn delta(id: &str, add: &str) -> Change {
        Change::Delta {
            task: "t".into(),
            chat: "c".into(),
            id: id.into(),
            kind: DeltaKind::Text,
            add: add.into(),
        }
    }

    fn said(id: &str, text: &str) -> Change {
        let body = Body::Agent {
            id: id.into(),
            text: text.into(),
        };
        let at = "2026-12-14T13:19:08.120Z".into();
        let event = Event {
            v: 1,
            seq: 1,
            at,
            task: "t".into(),
            chat: "c".into(),
            turn: 1,
            helper: None,
            body,
        };
        Change::Event { event }
    }

    fn connected(hub: &Hub) -> Arc<Window> {
        let w = Arc::new(Window::default());
        hub.add_window(&w);
        w
    }

    #[test]
    fn pieces_of_one_text_are_sent_together() {
        let hub = Hub::default();
        let w = connected(&hub);
        for c in [
            delta("a", "He"),
            delta("a", "llo"),
            delta("b", "x"),
            said("a", "Hello"),
            delta("b", "y"),
        ] {
            hub.change(c);
        }
        let want = vec![
            delta("a", "Hello"),
            delta("b", "x"),
            said("a", "Hello"),
            delta("b", "y"),
        ];
        assert_eq!(lock(&w.out).changes, want);
    }

    #[test]
    fn a_window_that_comes_later_gets_the_text_so_far() {
        let hub = Hub::default();
        for c in [
            delta("a", "He"),
            delta("b", "Wor"),
            delta("a", "llo"),
            delta("b", "ld"),
            said("a", "Hello"),
        ] {
            hub.change(c);
        }
        assert_eq!(
            lock(&connected(&hub).out).changes,
            vec![delta("b", "World")]
        );
    }

    #[tokio::test]
    async fn changes_go_out_at_most_once_per_16_ms_and_a_stuck_window_holds_up_nobody() {
        let hub = Hub::default();
        let (quick, stuck) = (connected(&hub), connected(&hub));
        let (there, mut here) = tokio::io::duplex(1 << 20);
        let (nowhere, _keep) = tokio::io::duplex(1);
        tokio::spawn(async move { quick.write(there).await });
        tokio::spawn(async move { stuck.write(nowhere).await });
        let began = Instant::now();
        for _ in 0..200 {
            hub.change(delta("a", "x"));
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let (mut batches, mut text) = (0, 0);
        while text < 200 {
            let push: Push =
                serde_json::from_slice(&frame::read(&mut here).await.unwrap()).unwrap();
            let Push::Changes { changes } = push else {
                continue;
            };
            batches += 1;
            for c in changes {
                let Change::Delta { add, .. } = c else {
                    panic!("{c:?}")
                };
                text += add.len();
            }
        }
        let most = began.elapsed().as_millis() / 16 + 2;
        assert!(
            batches > 1 && batches <= most,
            "{batches} batches, at most {most}"
        );
    }
}
