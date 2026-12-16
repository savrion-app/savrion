//! Brings chats over from Claude Code and Codex. Their files are only read, by the crate `old`.
//!
//! First comes the list: a task for each chat, with its title and times and nothing of what was said. That is quick with
//! thousands of them. What was said follows one chat at a time in the background, and at once for a chat that is opened.
//! Claude Code deletes a chat after 30 days, so a copy that is made early keeps it.
//!
//! A chat has a number made from what its own program calls it. So bringing it over twice gives the same task, and one that
//! went on over there in the meantime is copied again, unless it went on here too.

use crate::engine::{Engine, blocking, disk, project_id};
use crate::hub::lock;
use crate::{files, problem, time};
use protocol::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::{Extra, Old};
use tokio::sync::Notify;

#[derive(Default)]
pub struct Bring {
    places: old::Places,
    /// What the last look found.
    found: Mutex<Option<Vec<old::Found>>>,
    /// The chats that are being copied now.
    reading: Mutex<HashMap<Id, Arc<Mutex<()>>>>,
    /// Chats that can't be copied. Opening one tries it again.
    failed: Mutex<HashSet<Id>>,
    /// The `.env` values of projects, for a minute: they would be read again for each of thousands of chats.
    env: Mutex<HashMap<Id, (Instant, String)>>,
    wake: Notify,
    /// Search knows what was said in every chat.
    learned: AtomicBool,
}

impl Bring {
    pub fn open(fake: bool) -> Bring {
        let var = |name| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        // Tests and a second Savrion never read the chats of the user.
        let own = !fake && var("SAVRION_DATA").is_none();
        let home = || var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|_| own);
        let of = |ours, theirs, folder| {
            var(ours)
                .or_else(|| var(theirs).filter(|_| own))
                .or_else(|| Some(home()?.join(folder)))
        };
        let places = old::Places {
            claude: of("SAVRION_OLD_CLAUDE", "CLAUDE_CONFIG_DIR", ".claude"),
            codex: of("SAVRION_OLD_CODEX", "CODEX_HOME", ".codex"),
        };
        Bring {
            places,
            ..Bring::default()
        }
    }

    pub fn fresh(&self) -> bool {
        self.learned.load(Ordering::Relaxed)
    }
}

/// Where chats belong.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Home {
    Project(PathBuf),
    /// The folder isn't there anymore.
    Gone(PathBuf),
    /// A place that is no project, such as the home folder.
    None,
}

impl Home {
    fn key(&self) -> String {
        match self {
            Home::Project(p) => format!("p{}", project_id(&p.to_string_lossy())),
            Home::Gone(p) => format!("g{}", project_id(&p.to_string_lossy())),
            Home::None => "none".into(),
        }
    }
}

/// The project of a folder where an agent worked. Nothing of another computer is touched: that can hang, and it would sign in
/// there.
fn home_of(cwd: &str) -> Home {
    let path = Path::new(cwd);
    let far = cwd.starts_with(r"\\") || cwd.starts_with("//");
    if cwd.is_empty() || !path.is_absolute() && !far {
        return match cwd.is_empty() {
            true => Home::None,
            // Such as `/home/me/shop` of a Linux inside Windows.
            false => Home::Gone(path.into()),
        };
    }
    if far {
        return Home::Gone(path.into());
    }
    let user =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let same =
        |a: &Path, b: &Path| project_id(&a.to_string_lossy()) == project_id(&b.to_string_lossy());
    let none = |p: &Path| {
        let of_user = |u: &PathBuf| {
            let names = [
                "Desktop",
                "Documents",
                "Downloads",
                "OneDrive",
                "OneDrive\\Desktop",
                "OneDrive\\Documents",
            ];
            same(p, u) || names.iter().any(|n| same(p, &u.join(n)))
        };
        p.parent().is_none() || user.as_ref().is_some_and(of_user) || same(p, &std::env::temp_dir())
    };
    let there = path.is_dir();
    for top in path.ancestors().filter(|p| !none(p)) {
        let git = top.join(".git");
        if git.is_dir() {
            return Home::Project(top.into());
        }
        if git.is_file() {
            return Home::Project(main_of(&git).unwrap_or_else(|| top.into()));
        }
    }
    match there {
        true if none(path) => Home::None,
        true => Home::Project(path.into()),
        false => Home::Gone(path.into()),
    }
}

/// A second folder of a repository has a file that names the first one: `gitdir: C:/shop/.git/worktrees/blue`.
fn main_of(git: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(git).ok()?;
    let to = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
    let trees = to.parent().filter(|p| p.ends_with("worktrees"))?;
    let main = trees.parent().filter(|p| p.ends_with(".git"))?.parent()?;
    main.is_dir().then(|| main.components().collect())
}

/// The same for the same chat, always, and in the order of time like any other id.
fn number(kind: &str, c: &old::Found) -> Id {
    let hash = Sha256::digest(format!("{kind} {:?} {}", c.agent, c.session));
    let mut low = [0; 16];
    low[6..].copy_from_slice(&hash[..10]);
    time::ulid(u128::from(c.began) << 80 | u128::from_be_bytes(low))
}

fn many(n: usize) -> u32 {
    n.try_into().unwrap_or(u32::MAX)
}

/// This chat is here, and as far as it got over there.
fn is_here(e: &Engine, c: &old::Found) -> bool {
    let extra = lock(&e.extras).get(&number("task", c)).cloned();
    extra.is_some_and(|x| {
        x.old
            .as_ref()
            .is_none_or(|o| !x.is_old() || (o.size, o.modified) == (c.size, c.modified))
    })
}

/// Chats that still have to be copied, the newest first.
fn left(e: &Engine) -> Vec<Id> {
    let extras = lock(&e.extras);
    let failed = lock(&e.bring.failed);
    let wanted = |x: &Extra| x.is_old() && x.old.as_ref().is_some_and(|o| o.read.is_none());
    let mut all: Vec<Id> = extras
        .iter()
        .filter(|(id, x)| wanted(x) && !failed.contains(*id))
        .map(|(id, _)| id.clone())
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

fn grouped(found: &[old::Found]) -> BTreeMap<Home, Vec<&old::Found>> {
    // Thousands of chats stand in a few folders, and each look at a folder takes a moment.
    let mut homes: HashMap<&str, Home> = HashMap::new();
    let mut groups: BTreeMap<Home, Vec<&old::Found>> = BTreeMap::new();
    for c in found {
        let home = homes
            .entry(&c.cwd)
            .or_insert_with(|| home_of(&c.cwd))
            .clone();
        groups.entry(home).or_default().push(c);
    }
    groups
}

pub fn look(e: &Engine) -> Result<Reply, Problem> {
    let listed = old::list(&e.bring.places);
    let mut projects: Vec<OldProject> = vec![];
    for (home, chats) in grouped(&listed.chats) {
        let of = |kind| many(chats.iter().filter(|c| c.agent == kind).count());
        let name = |p: &Path| {
            p.file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned()
        };
        projects.push(OldProject {
            key: home.key(),
            name: match &home {
                Home::Project(p) | Home::Gone(p) => name(p),
                Home::None => "Chats without a project".into(),
            },
            folder: match &home {
                Home::Project(p) | Home::Gone(p) => Some(p.to_string_lossy().into_owned()),
                Home::None => None,
            },
            gone: matches!(home, Home::Gone(_)),
            claude: of(AgentKind::Claude),
            codex: of(AgentKind::Codex),
            here: many(chats.iter().filter(|c| is_here(e, c)).count()),
            last: time::text(chats.iter().map(|c| c.last).max().unwrap_or(0)),
        });
    }
    projects.sort_by(|a, b| b.last.cmp(&a.last));
    let there = |place: &Option<PathBuf>, kind| place.as_ref().filter(|p| p.is_dir()).map(|_| kind);
    let programs = [
        there(&e.bring.places.claude, AgentKind::Claude),
        there(&e.bring.places.codex, AgentKind::Codex),
    ];
    let s = listed.skipped;
    *lock(&e.bring.found) = Some(listed.chats);
    Ok(Reply::Old {
        old: OldChats {
            projects,
            programs: programs.into_iter().flatten().collect(),
            skipped: OldSkipped {
                empty: s.empty,
                helpers: s.helpers,
                doubles: s.doubles,
                broken: s.broken,
            },
            left: many(left(e).len()),
        },
    })
}

pub fn bring(e: &Arc<Engine>, keys: &[String], setting: Setting) -> Result<Reply, Problem> {
    let known = lock(&e.bring.found).clone();
    let found = known.unwrap_or_else(|| old::list(&e.bring.places).chats);
    let (mut chats, mut projects) = (0, 0);
    let groups: Vec<_> = grouped(&found)
        .into_iter()
        .filter(|(h, _)| keys.contains(&h.key()))
        .collect();
    // The window repeats the import after each choice. Ask before changing any chats.
    for (home, _) in &groups {
        if let Home::Project(folder) = home
            && let Ok(found) = e.git.look(folder)
        {
            e.git.ask_programs(&found.folder)?;
        }
    }
    for (home, all) in groups {
        let mut project = None;
        if let Home::Project(folder) = &home {
            let before = e.hub.projects().len();
            // With a folder that Git doesn't want to open, its chats still come along.
            match e.add_project(&folder.to_string_lossy()) {
                Ok(Reply::Project { project: p }) => {
                    projects += many(e.hub.projects().len() - before);
                    project = Some(p);
                }
                Err(p) if p.kind == ProblemKind::FolderPrograms => return Err(p),
                _ => {}
            }
        }
        let env = env_of(e, project.as_ref());
        let mut tasks = vec![];
        for c in all {
            let (id, old) = (number("task", c), old_of(c));
            let known = lock(&e.extras).get(&id).cloned();
            match (known, e.hub.task(&id)) {
                (Some(mut x), Some(mut t)) => {
                    if !is_here(e, c) && t.deleted.is_none() && e.let_go(&id) {
                        x.old = Some(old);
                        t.since = time::text(c.last);
                        tasks.push((t, x));
                        chats += 1;
                    }
                }
                // Of a project that isn't in the list: it comes back with the project.
                (Some(_), None) => {}
                (None, _) => {
                    let gone = matches!(home, Home::Gone(_))
                        || project.is_none() && matches!(home, Home::Project(_));
                    tasks.push((
                        task_of(c, project.as_ref(), gone, setting, &env),
                        extra_of(old),
                    ));
                    chats += 1;
                }
            }
        }
        e.store.put_tasks(&tasks).map_err(disk)?;
        for (task, x) in tasks {
            lock(&e.extras).insert(task.id.clone(), x);
            e.hub.change(Change::Task { task });
        }
        if let Some(mut p) = project {
            p.tasks = e
                .hub
                .tasks_of(&p.id)
                .iter()
                .filter(|t| t.deleted.is_none())
                .count() as u64;
            let last = all_last(&found, &home);
            // A project that was just added isn't the one that was used last.
            if p.used > last && projects > 0 {
                p.used = last;
            }
            e.store.put_project(&p).map_err(disk)?;
            e.hub.change(Change::Project { project: p });
        }
    }
    lock(&e.bring.failed).clear();
    e.bring.wake.notify_one();
    Ok(Reply::Brought { chats, projects })
}

fn all_last(found: &[old::Found], home: &Home) -> Time {
    let mine = grouped(found).remove(home).unwrap_or_default();
    time::text(mine.iter().map(|c| c.last).max().unwrap_or(0))
}

fn old_of(c: &old::Found) -> Old {
    Old {
        file: c.file.clone(),
        session: c.session.clone(),
        cwd: c.cwd.clone(),
        size: c.size,
        modified: c.modified,
        read: None,
    }
}

fn extra_of(old: Old) -> Extra {
    Extra {
        session: Some(old.session.clone()),
        old: Some(old),
        ..Extra::default()
    }
}

fn task_of(
    c: &old::Found,
    project: Option<&Project>,
    gone: bool,
    setting: Setting,
    env: &str,
) -> Task {
    Task {
        id: number("task", c),
        project: project.map(|p| p.id.clone()).unwrap_or_default(),
        chat: number("chat", c),
        title: store::without(&c.title, env),
        agent: c.agent,
        model: None,
        effort: None,
        setting,
        state: TaskState::Answered,
        since: time::text(c.last),
        created: time::text(c.began),
        lines: Lines::default(),
        question: None,
        problem: None,
        queue: vec![],
        context: None,
        merge: None,
        seq: 0,
        now: None,
        deleted: None,
        checks: vec![],
        running_checks: None,
        moving: None,
        github: None,
        setup: None,
        works: if project.is_some() {
            WorksIn::Folder
        } else {
            WorksIn::Alone
        },
        folder: project.map(|p| p.folder.clone()),
        also: vec![],
        keeping: None,
        no_undo: vec![],
        beside: vec![],
        subagents: 0,
        asked_by: None,
        put: Put {
            from: Some(OldFrom {
                agent: c.agent,
                folder: c.cwd.clone(),
                gone,
                on: false,
            }),
            ..Put::default()
        },
        solve: None,
        programs: vec![],
        account: String::new(),
        capped: None,
        kept: vec![],
        goes_on: None,
    }
}

/// The values of the `.env` files that are there now. They may have been said in an old chat.
fn env_of(e: &Engine, project: Option<&Project>) -> String {
    let Some(project) = project else {
        return String::new();
    };
    if let Some((_, env)) = lock(&e.bring.env)
        .get(&project.id)
        .filter(|(at, _)| at.elapsed().as_secs() < 60)
    {
        return env.clone();
    }
    let mut all = String::new();
    for f in e.git.env_files(project).unwrap_or_default() {
        if let Ok(bytes) = std::fs::read(Path::new(&project.folder).join(&f)) {
            all += &crate::setup::values_of(&f, &files::decode(&bytes));
            all.push('\n');
        }
    }
    lock(&e.bring.env).insert(project.id.clone(), (Instant::now(), all.clone()));
    all
}

/// Copies what was said, if this chat comes from another program and isn't here as it is there now. For any other chat it
/// does nothing.
pub fn need(e: &Arc<Engine>, task: &Id) -> Result<(), Problem> {
    let wanted = || {
        let x = lock(&e.extras).get(task).cloned()?;
        let old = x.old.clone().filter(|_| x.is_old())?;
        let now = old::stamp(&old.file);
        // Its own program deleted it. What we have is what there is.
        let same = old.read.is_some() && now.is_none_or(|now| Some(now) == old.read);
        (!same).then_some((x, old, now))
    };
    if wanted().is_none() {
        return Ok(());
    }
    let turn = lock(&e.bring.reading)
        .entry(task.clone())
        .or_default()
        .clone();
    let held = lock(&turn);
    // Someone else can have copied it while we waited.
    let done = match wanted() {
        Some((x, old, now)) => copy(e, task, x, old, now),
        None => Ok(()),
    };
    drop(held);
    lock(&e.bring.reading).remove(task);
    match &done {
        Ok(()) => lock(&e.bring.failed).remove(task),
        Err(_) => lock(&e.bring.failed).insert(task.clone()),
    };
    done
}

fn copy(
    e: &Arc<Engine>,
    id: &Id,
    mut x: Extra,
    mut old: Old,
    now: Option<(u64, u64)>,
) -> Result<(), Problem> {
    let Some(mut task) = e.hub.task(id) else {
        return Ok(());
    };
    let name = name_of(task.agent);
    let Some(now) = now else {
        let text = format!("{name} deleted this chat before Savrion could copy it.");
        return Err(problem(&text, Some(old.file.display().to_string())));
    };
    if !e.let_go(id) {
        return Ok(());
    }
    let mut pictures = vec![];
    let mut keep = |name: &str, base64: &str| {
        let file = files::keep(&e.data, name, base64)
            .ok()?
            .to_string_lossy()
            .into_owned();
        pictures.push(file.clone());
        Some(file)
    };
    let cant = |e: std::io::Error| {
        problem(
            "Savrion can't read the file of this chat.",
            Some(e.to_string()),
        )
    };
    let mut chat = old::read(task.agent, &old.file, &old.cwd, &mut keep).map_err(cant)?;
    files::belongs(&e.data, id, &pictures);
    let turn = chat.lines.last().map_or(0, |l| l.turn);
    let mut missing = vec![];
    match chat.broken {
        0 => {}
        1 => missing.push("1 line of its file can't be read".to_string()),
        n => missing.push(format!("{n} lines of its file can't be read")),
    }
    match chat.pictures {
        0 => {}
        1 => missing
            .push("1 picture is too large or of a kind that Savrion doesn't show".to_string()),
        n => missing.push(format!(
            "{n} pictures are too large or of a kind that Savrion doesn't show"
        )),
    }
    if !missing.is_empty() {
        let at = chat.lines.first().map_or(0, |l| l.at);
        let text = format!(
            "Not everything came along from {name}: {}.",
            missing.join(", and ")
        );
        chat.lines.insert(
            0,
            old::Line {
                at,
                turn: 1,
                body: Body::Note { text },
            },
        );
    }
    let env = env_of(e, e.hub.project(&task.project).as_ref());
    let lines = chat
        .lines
        .into_iter()
        .map(|l| (time::text(l.at), l.turn, l.body))
        .collect();
    task.seq = e
        .store
        .fill(id, &task.chat, &env, lines, crate::task::shortened)
        .map_err(disk)?;
    (old.read, old.size, old.modified) = (Some(now), now.0, now.1);
    (x.turn, x.old) = (turn, Some(old));
    e.store.put_task(&task, &x).map_err(disk)?;
    lock(&e.extras).insert(id.clone(), x);
    e.hub.change(Change::Task { task });
    Ok(())
}

pub fn name_of(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Claude => "Claude Code",
        AgentKind::Codex => "Codex",
        _ => "The agent",
    }
}

/// Copies what still has to be copied, and keeps Search up to date with chats that it doesn't know yet.
pub async fn run(e: Arc<Engine>) {
    // The window comes first.
    tokio::time::sleep(Duration::from_millis(if e.fake { 50 } else { 2000 })).await;
    let engine = e.clone();
    let _ = blocking(move || {
        let mut chats: Vec<(Time, Id)> = engine
            .hub
            .tasks()
            .into_iter()
            .map(|t| (t.since, t.chat))
            .collect();
        chats.sort_by(|a, b| b.cmp(a));
        for (_, chat) in chats {
            let _ = engine.store.learn(&chat);
        }
        Ok(())
    })
    .await;
    e.bring.learned.store(true, Ordering::Relaxed);
    loop {
        let mut said = Instant::now();
        loop {
            let all = left(&e);
            let Some(id) = all.first().cloned() else {
                break;
            };
            let engine = e.clone();
            let _ = blocking(move || need(&engine, &id)).await;
            if said.elapsed() > Duration::from_millis(300) || all.len() == 1 {
                said = Instant::now();
                e.hub.change(Change::OldLeft {
                    left: many(all.len() - 1),
                });
            }
        }
        e.bring.wake.notified().await;
    }
}

/// The newest messages with these words, in chats that the user can open.
pub fn find(e: &Engine, text: &str, limit: u32) -> Result<Reply, Problem> {
    let tasks = e.hub.tasks().into_iter().filter(|t| t.deleted.is_none());
    let chats: HashMap<Id, Id> = tasks.map(|t| (t.chat, t.id)).collect();
    let found = e
        .store
        .search(text, limit.clamp(1, 200) as usize, 3, |c| {
            chats.contains_key(c)
        })
        .map_err(disk)?;
    let line = |s: store::Said| {
        Some(SaidLine {
            task: chats.get(&s.chat)?.clone(),
            chat: s.chat,
            seq: s.seq,
            at: s.at,
            mine: s.mine,
            text: s.text,
        })
    };
    Ok(Reply::Said {
        said: found.into_iter().filter_map(line).collect(),
        fresh: e.bring.fresh() && left(e).is_empty(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_leads_to_its_project() {
        let d = tempfile::tempdir().unwrap();
        // Not under the temp folder of the user by name, because that one is no project.
        let top = d.path().canonicalize().unwrap();
        let top = PathBuf::from(top.to_string_lossy().trim_start_matches(r"\\?\"));
        let make = |p: &str| std::fs::create_dir_all(top.join(p)).unwrap();
        make("shop/.git/worktrees/blue");
        make("shop/src/deep");
        make("blue/src");
        make("notes");
        let to = top
            .join("shop/.git/worktrees/blue")
            .display()
            .to_string()
            .replace('\\', "/");
        std::fs::write(top.join("blue/.git"), format!("gitdir: {to}\n")).unwrap();
        let of = |p: &str| match home_of(&top.join(p).to_string_lossy()) {
            Home::Project(p) => format!("project {}", p.strip_prefix(&top).unwrap().display()),
            Home::Gone(p) => format!(
                "gone {}",
                p.strip_prefix(&top)
                    .unwrap()
                    .display()
                    .to_string()
                    .replace('\\', "/")
            ),
            Home::None => "none".into(),
        };
        assert_eq!(of("shop"), "project shop");
        assert_eq!(of("shop/src/deep"), "project shop");
        assert_eq!(of("shop/src/gone/for/good"), "project shop");
        assert_eq!(
            of("blue/src"),
            "project shop",
            "a second folder of the same repository"
        );
        assert_eq!(
            of("notes"),
            "project notes",
            "without Git the folder itself is the project"
        );
        assert_eq!(of("other/app"), "gone other/app");
        assert!(home_of("") == Home::None);
        assert!(matches!(home_of(r"\\server\share\app"), Home::Gone(_)));
        assert!(
            home_of(&std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap())
                == Home::None
        );
    }
}
