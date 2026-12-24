//! Starts the real engine with the fake agent in temporary folders, and talks to it like a window does.

use crate::{frame, hidden, place};
use protocol::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::{sleep, timeout};

#[cfg(windows)]
pub type Pipe = tokio::net::windows::named_pipe::NamedPipeClient;
#[cfg(unix)]
pub type Pipe = tokio::net::UnixStream;

pub async fn open_pipe(name: &str) -> std::io::Result<Pipe> {
    #[cfg(windows)]
    return tokio::net::windows::named_pipe::ClientOptions::new().open(name);
    #[cfg(unix)]
    return tokio::net::UnixStream::connect(name).await;
}

/// A folder for the engine, and a project with one commit.
pub struct Place {
    tmp: TempDir,
}

/// Everything the tests start ends with this test program, also when it's killed: an engine with a terminal open would
/// stay for good otherwise. Windows closes the job with the program, and that ends all that is in it.
#[cfg(windows)]
fn end_with_the_tests() {
    use std::mem::{size_of_val, zeroed};
    use std::ptr::{addr_of, null};
    use windows_sys::Win32::System::JobObjects::*;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: plain calls with values that live long enough. The handle stays open on purpose, and nobody inherits it.
        unsafe {
            let job = CreateJobObjectW(null(), null());
            assert!(!job.is_null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let (data, size) = (addr_of!(limits).cast(), size_of_val(&limits) as u32);
            let what = JobObjectExtendedLimitInformation;
            assert!(SetInformationJobObject(job, what, data, size) != 0);
            assert!(AssignProcessToJobObject(job, GetCurrentProcess()) != 0);
        }
    });
}

/// Is killed when it's dropped, also when a test fails.
pub struct Engine(pub Child);

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Place {
    pub fn new() -> Self {
        #[cfg(windows)]
        end_with_the_tests();
        // The engine names its folders by their real path. On macOS the temporary folder is behind a link
        // (/var is /private/var), so start from the real one to compare paths.
        #[cfg(unix)]
        let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        #[cfg(not(unix))]
        let tmp = tempfile::tempdir().unwrap();
        let p = Self { tmp };
        // Some tests put data here before either program starts.
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            std::fs::set_permissions(p.tmp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(p.data())
                .unwrap();
        }
        let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/shop");
        for file in ["package.json", "src/cart.js", "test/cart.test.js"] {
            let to = p.project().join(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(shop.join(file), to).unwrap();
        }
        // So that the same bytes come out of Git as went in.
        std::fs::write(p.project().join(".gitattributes"), "* -text\n").unwrap();
        p.git(&["init", "-q", "-b", "main"]);
        p.git(&["config", "user.name", "Test"]);
        p.git(&["config", "user.email", "test@example.com"]);
        p.git(&["add", "-A"]);
        p.git(&["commit", "-q", "-m", "Start"]);
        p
    }

    pub fn data(&self) -> PathBuf {
        self.tmp.path().join("data")
    }

    pub fn project(&self) -> PathBuf {
        self.tmp.path().join("shop")
    }

    /// Never looks at the settings of this account.
    pub fn git(&self, args: &[&str]) -> String {
        let out = hidden::command("git")
            .current_dir(self.project())
            .args(args)
            .env("GIT_CONFIG_GLOBAL", self.tmp.path().join("no-settings"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().into()
    }

    pub fn command(&self, speed: &str, args: &[&str]) -> Command {
        // A copy of it, when others build at the same time: Windows can't replace a program that runs.
        let engine = std::env::var("SAVRION_TEST_ENGINE");
        let mut c =
            hidden::command(engine.unwrap_or_else(|_| env!("CARGO_BIN_EXE_savrion-engine").into()));
        // Not the Git settings of this account.
        c.env("GIT_CONFIG_GLOBAL", self.tmp.path().join("no-settings"))
            .env("GIT_CONFIG_NOSYSTEM", "1");
        c.args(args)
            .env("SAVRION_DATA", self.data())
            .env("SAVRION_FAKE_SPEED", speed)
            .env_remove("SAVRION_FAKE")
            .env_remove("SAVRION_FAKE_LIMITS");
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        c
    }

    pub fn start(&self, speed: &str) -> Engine {
        Engine(self.command(speed, &["--fake"]).spawn().unwrap())
    }

    /// A window that knows the secret. Waits until the engine is there.
    pub async fn window(&self) -> Window {
        let began = Instant::now();
        loop {
            if let Ok(text) = std::fs::read_to_string(place::address(&self.data()))
                && let Some((name, secret)) = text.trim().split_once('\n')
                && let Ok(pipe) = open_pipe(name).await
            {
                let mut w = Window::new(pipe);
                let hello = Call::Hello {
                    v: VERSION,
                    secret: secret.into(),
                };
                if w.try_ask(hello).await.is_some_and(|r| r.is_ok()) {
                    w.until("the snapshot", |w| w.ready).await;
                    return w;
                }
            }
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "the engine doesn't answer"
            );
            sleep(Duration::from_millis(10)).await;
        }
    }
}

pub struct Window {
    read: tokio::io::ReadHalf<Pipe>,
    pub write: tokio::io::WriteHalf<Pipe>,
    next: u64,
    pub ready: bool,
    pub projects: BTreeMap<Id, Project>,
    pub tasks: BTreeMap<Id, Task>,
    pub events: Vec<Event>,
    pub agents: Vec<AgentInfo>,
    pub looking: bool,
    /// The engine knows the numbers of messages.
    pub once: bool,
    pub allowed: Vec<AllowRule>,
    pub caps: Vec<Cap>,
    /// The last list of changed files of each task, and how many lists came.
    pub files: BTreeMap<Id, (Vec<String>, usize)>,
    /// What each clone said about its progress.
    pub cloning: BTreeMap<Id, Vec<String>>,
    /// What the engine knows of each project on GitHub, and what a sign-in there said.
    pub github: BTreeMap<Id, GitHub>,
    pub signing_in: Vec<(Option<String>, bool, Option<Problem>)>,
    /// What each open folder holds now, and how many lists came for it without asking.
    pub folders: BTreeMap<(Id, String), (Vec<TreeEntry>, usize)>,
    /// What came for each file that a test watches.
    pub files_at: BTreeMap<(Id, String), Vec<Option<FileAt>>>,
    /// What searches found, as it came.
    pub found: Vec<(Id, Vec<SearchFile>, Option<SearchEnd>)>,
    pub terms: BTreeMap<Id, TermInfo>,
    pub autos: BTreeMap<Id, Automation>,
    pub skills: Vec<SkillList>,
    pub no_git: Option<Problem>,
    pub waits: Vec<Wait>,
    pub clashes: Vec<TaskClash>,
    /// Output of terminals as it came: which one, where it begins, and the text.
    pub output: Vec<(Id, u64, String)>,
    /// All pieces of text, one after the other.
    pub written: String,
    pub replies: BTreeMap<u64, Result<Reply, Problem>>,
    /// What came of each answer on the side, and what it did for that.
    pub aside: BTreeMap<Id, (String, Vec<String>)>,
    /// What the agent thinks the user says next, by task.
    pub suggested: BTreeMap<Id, String>,
    /// What agents want to do with a page: which use, of which task, and what.
    pub pages: Vec<(Id, Id, PageDo)>,
}

impl Window {
    pub fn new(pipe: Pipe) -> Self {
        let (read, write) = tokio::io::split(pipe);
        Self {
            read,
            write,
            next: 0,
            ready: false,
            looking: false,
            once: false,
            projects: BTreeMap::new(),
            tasks: BTreeMap::new(),
            events: vec![],
            suggested: BTreeMap::new(),
            aside: BTreeMap::new(),
            agents: vec![],
            allowed: vec![],
            caps: vec![],
            files: BTreeMap::new(),
            cloning: BTreeMap::new(),
            github: BTreeMap::new(),
            signing_in: vec![],
            folders: BTreeMap::new(),
            files_at: BTreeMap::new(),
            found: vec![],
            terms: BTreeMap::new(),
            autos: BTreeMap::new(),
            skills: vec![],
            no_git: None,
            waits: vec![],
            clashes: vec![],
            output: vec![],
            written: String::new(),
            replies: BTreeMap::new(),
            pages: vec![],
        }
    }

    /// False: the engine is gone.
    pub async fn hear(&mut self) -> bool {
        let got = timeout(Duration::from_secs(30), frame::read(&mut self.read)).await;
        let got = got.unwrap_or_else(|_| {
            let tasks: Vec<_> = self
                .tasks
                .values()
                .map(|t| {
                    (
                        &t.title, t.setting, t.state, &t.problem, &t.keeping, &t.solve,
                    )
                })
                .collect();
            let last: Vec<_> = self.events.iter().rev().take(12).map(|e| &e.body).collect();
            panic!(
                "the engine is silent. Tasks: {tasks:?}. The last events, newest first: {last:#?}"
            )
        });
        let Ok(json) = got else { return false };
        match serde_json::from_slice(&json).unwrap() {
            Push::Reply { id, result } => {
                let result = match result {
                    Outcome::Ok(r) => Ok(r),
                    Outcome::Err(p) => Err(p),
                };
                assert!(self.replies.insert(id, result).is_none(), "two replies");
            }
            Push::Snapshot { snapshot } => {
                self.projects = snapshot
                    .projects
                    .into_iter()
                    .map(|p| (p.id.clone(), p))
                    .collect();
                self.tasks = snapshot
                    .tasks
                    .into_iter()
                    .map(|t| (t.id.clone(), t))
                    .collect();
                self.agents = snapshot.agents;
                self.looking = snapshot.looking;
                self.once = snapshot.once;
                self.allowed = snapshot.allowed;
                self.caps = snapshot.caps;
                self.skills = snapshot.skills;
                (self.no_git, self.waits) = (snapshot.git, snapshot.waits);
                self.clashes = snapshot.clashes;
                self.terms = (snapshot.terms.into_iter())
                    .map(|t| (t.id.clone(), t))
                    .collect();
                self.autos = (snapshot.autos.into_iter())
                    .map(|a| (a.id.clone(), a))
                    .collect();
                self.ready = true;
            }
            Push::Page { id, task, what, .. } => self.pages.push((id, task, what)),
            Push::Changes { changes } => changes.into_iter().for_each(|c| self.change(c)),
        }
        true
    }

    fn change(&mut self, change: Change) {
        match change {
            Change::Project { project } => {
                self.projects.insert(project.id.clone(), project);
            }
            Change::ProjectGone { id } => {
                self.projects.remove(&id);
            }
            Change::Task { task } => {
                self.tasks.insert(task.id.clone(), task);
            }
            Change::TaskGone { id } => {
                self.tasks.remove(&id);
            }
            Change::Event { event } => self.events.push(event),
            Change::Delta {
                kind: DeltaKind::Text,
                add,
                ..
            } => self.written += &add,
            Change::Aside { id, add, doing } => {
                let one = self.aside.entry(id).or_default();
                one.0 += &add;
                one.1.extend(doing);
            }
            Change::Suggested { task, text } => drop(self.suggested.insert(task, text)),
            Change::Agents { agents } => self.agents = agents,
            Change::Looking { on } => self.looking = on,
            Change::Git { problem } => self.no_git = problem,
            Change::Waits { waits } => self.waits = waits,
            Change::Clashes { clashes } => self.clashes = clashes,
            Change::Allowed { allowed } => self.allowed = allowed,
            Change::Caps { caps } => self.caps = caps,
            Change::Cloning { id, phase, .. } => self.cloning.entry(id).or_default().push(phase),
            Change::Tree {
                task,
                folder,
                entries,
            } => {
                let seen = self.folders.entry((task, folder)).or_default();
                *seen = (entries, seen.1 + 1);
            }
            Change::FileAt { task, path, at } => {
                self.files_at.entry((task, path)).or_default().push(at)
            }
            Change::Search { id, files, end } => self.found.push((id, files, end)),
            Change::Term { term } => {
                self.terms.insert(term.id.clone(), term);
            }
            Change::TermGone { id } => {
                self.terms.remove(&id);
            }
            Change::Auto { auto } => {
                self.autos.insert(auto.id.clone(), auto);
            }
            Change::AutoGone { id } => {
                self.autos.remove(&id);
            }
            Change::TermOutput { term, at, data } => self.output.push((term, at, data)),
            Change::GitHub { github } => {
                self.github.insert(github.project.clone(), github);
            }
            Change::GitHubSignIn {
                code,
                done,
                problem,
                ..
            } => self.signing_in.push((code, done, problem)),
            Change::TaskFiles { task, files, .. } => {
                let seen = self.files.entry(task).or_default();
                *seen = (files.into_iter().map(|f| f.path).collect(), seen.1 + 1);
            }
            _ => {}
        }
    }

    /// Doesn't wait for the reply. It ends up in `replies`.
    pub async fn send(&mut self, id: u64, call: Call) {
        frame::write(
            &mut self.write,
            &serde_json::to_vec(&Request { id, call }).unwrap(),
        )
        .await
        .unwrap();
    }

    /// None: the engine ended before it replied.
    pub async fn try_ask(&mut self, call: Call) -> Option<Result<Reply, Problem>> {
        self.next += 1;
        let id = self.next;
        let json = serde_json::to_vec(&Request { id, call }).unwrap();
        // If this fails there can still be something to read.
        let _ = frame::write(&mut self.write, &json).await;
        loop {
            if let Some(r) = self.replies.remove(&id) {
                return Some(r);
            }
            if !self.hear().await {
                return None;
            }
        }
    }

    pub async fn ask(&mut self, call: Call) -> Result<Reply, Problem> {
        self.try_ask(call).await.expect("the engine ended")
    }

    /// Looks at what changed, like someone who is about to merge it.
    pub async fn seen(&mut self, task: &Id) -> String {
        let files = Call::TaskFiles {
            task: task.clone(),
            from: None,
        };
        match self.ask(files).await {
            Ok(Reply::Files { state, .. }) => state,
            other => panic!("{other:?}"),
        }
    }

    pub async fn until(&mut self, what: &str, is: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !is(self) {
            assert!(
                began.elapsed() < Duration::from_secs(60),
                "{what} never came: {:#?}",
                self.tasks
            );
            assert!(self.hear().await, "the engine ended before {what}");
        }
    }

    pub async fn state(&mut self, id: &Id, state: TaskState) {
        self.until(&format!("{state:?}"), |w| {
            w.tasks.get(id).is_some_and(|t| t.state == state)
        })
        .await;
    }

    pub fn task(&self, id: &Id) -> &Task {
        &self.tasks[id]
    }

    pub async fn add_project(&mut self, folder: &Path) -> Project {
        match self
            .ask(Call::ProjectAdd {
                folder: folder.to_string_lossy().into(),
            })
            .await
        {
            Ok(Reply::Project { project }) => project,
            other => panic!("{other:?}"),
        }
    }

    pub async fn start_task(&mut self, project: &Project, text: &str, setting: Setting) -> Id {
        match self.ask(start_call(project, text, setting)).await {
            Ok(Reply::Task { task }) => task.id,
            other => panic!("{other:?}"),
        }
    }

    pub async fn answer(
        &mut self,
        id: &Id,
        question: &Id,
        answer: &str,
    ) -> Option<Result<Reply, Problem>> {
        let given = vec![Given {
            answers: vec![answer.into()],
            text: None,
        }];
        self.try_ask(Call::TaskAnswer {
            task: id.clone(),
            question: question.clone(),
            given,
        })
        .await
    }

    /// Says yes to everything until the task has this state. Gives back what was asked.
    pub async fn allow_all(&mut self, id: &Id, state: TaskState) -> Vec<Question> {
        let mut asked: Vec<Question> = vec![];
        loop {
            let new = |w: &Self| {
                let q = w.tasks.get(id)?.question.clone()?;
                asked.iter().all(|a| a.id != q.id).then_some(q)
            };
            let there = |w: &Self| w.tasks.get(id).is_some_and(|t| t.state == state);
            self.until(&format!("{state:?}"), |w| there(w) || new(w).is_some())
                .await;
            let Some(q) = new(self) else { return asked };
            self.answer(id, &q.id, &q.parts[0].answers[0].id)
                .await
                .unwrap()
                .unwrap();
            asked.push(q);
        }
    }

    pub async fn chat(&mut self, id: &Id) -> Vec<Event> {
        // An answer can name a task before the news about it is here.
        self.until("the task of the chat", |w| w.tasks.contains_key(id))
            .await;
        let chat = self.task(id).chat.clone();
        match self
            .ask(Call::ChatRead {
                chat,
                before: None,
                limit: 5000,
                helper: None,
                main: false,
            })
            .await
        {
            Ok(Reply::Events {
                events,
                more: false,
            }) => events,
            other => panic!("{other:?}"),
        }
    }
}

pub fn start_call(project: &Project, text: &str, setting: Setting) -> Call {
    let (project, text) = (project.id.clone(), text.into());
    Call::TaskStart {
        subagent_model: None,
        project,
        text,
        files: vec![],
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting,
        works: Some(WorksIn::Copy),
        after_plan: None,
        send: None,
        from: None,
        account: None,
    }
}

pub fn send_call(task: &Id, text: &str, when: When) -> Call {
    Call::TaskSend {
        task: task.clone(),
        text: text.into(),
        files: vec![],
        when,
        until: None,
        limit: None,
        send: None,
    }
}

/// A newer Savrion kept this data in another way. This one touches nothing and says so.
#[tokio::test]
async fn data_of_a_newer_version_is_left_alone() {
    let p = Place::new();
    let data = p.data();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("format.json"), r#"{"format":99,"by":"9.0.0"}"#).unwrap();
    std::fs::write(data.join("tasks.jsonl"), "what nobody here understands").unwrap();
    let out = p
        .command("50", &[])
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    let says = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.code() == Some(1)
            && says.contains("9.0.0")
            && says.contains("Nothing was changed"),
        "{says}"
    );
    let mut names: Vec<_> = std::fs::read_dir(&data)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["engine.log", "format.json", "tasks.jsonl"]);
    assert_eq!(
        std::fs::read_to_string(data.join("tasks.jsonl")).unwrap(),
        "what nobody here understands"
    );
}

/// The snapshot for Undo that a delete takes after its reply: one after the last turn. The chat also has the snapshot from
/// before the first message, so any snapshot isn't enough.
pub fn snapshot_after_the_turn(chat: &[Event]) -> bool {
    chat.iter()
        .rposition(|e| matches!(e.body, Body::TurnStopped { .. } | Body::TurnDone { .. }))
        .is_some_and(|end| {
            chat[end + 1..]
                .iter()
                .any(|e| matches!(e.body, Body::Snapshot { .. }))
        })
}
