//! More than one account of Claude Code or Codex. The usual one is what the agent has by itself. Each other one is a folder
//! where the agent's own program keeps its sign-in, its settings and its chats: Savrion only says which folder, and never
//! looks in it for a sign-in. Work never moves to another account by itself.
//!
//! The list is in `accounts.json`, folders that Savrion makes are in `accounts`.

use crate::engine::{Asker, Engine, blocking, disk};
use crate::hub::{busy, lock};
use crate::plugins::Other;
use crate::{problem, time};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const KINDS: [AgentKind; 2] = [AgentKind::Claude, AgentKind::Codex];
/// How the usual account is called until the user says it otherwise.
pub const USUAL: &str = "Usual account";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    all: Vec<One>,
    /// Off the list, with their folder still there.
    gone: Vec<One>,
    /// How the user calls the usual ones.
    usual: Vec<(AgentKind, String)>,
    /// What new tasks of a project use. None for the usual one.
    projects: BTreeMap<Id, Vec<(AgentKind, Id)>>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct One {
    pub id: Id,
    pub agent: AgentKind,
    pub name: String,
    pub folder: PathBuf,
    pub ours: bool,
    pub same: bool,
}

impl One {
    pub fn other(&self) -> Other {
        Other {
            folder: self.folder.clone(),
            same: self.same,
        }
    }
}

pub struct Accounts {
    data: PathBuf,
    kept: Mutex<Kept>,
}

fn gone() -> Problem {
    problem(
        "This account isn’t in the list anymore. Choose another one.",
        None,
    )
}

#[cfg(not(target_os = "linux"))]
fn folder_of(path: &Path) -> String {
    path.to_string_lossy()
        .to_lowercase()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string()
}

fn account_folder(folder: &str) -> PathBuf {
    // An absolute Unix folder name may end in spaces or a literal quote.
    #[cfg(target_os = "linux")]
    if folder.starts_with('/') {
        return folder.into();
    }
    PathBuf::from(folder.trim().trim_matches('"'))
}

#[cfg(not(target_os = "linux"))]
fn same_folder(left: &Path, right: &Path) -> bool {
    folder_of(left) == folder_of(right)
}

#[cfg(target_os = "linux")]
fn same_folder(left: &Path, right: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // Account directories can have aliases on both case-sensitive and folded volumes.
    if left == right {
        return true;
    }
    let (Ok(a), Ok(b)) = (left.metadata(), right.metadata()) else {
        return false;
    };
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

impl Accounts {
    pub fn open(data: &Path) -> Accounts {
        let data = data.to_owned();
        Accounts {
            kept: Mutex::new(computer::load(&data.join("accounts.json")).unwrap_or_default()),
            data,
        }
    }

    fn change<T>(&self, how: impl FnOnce(&mut Kept) -> Result<T, Problem>) -> Result<T, Problem> {
        let mut kept = lock(&self.kept);
        let mut new = kept.clone();
        let done = how(&mut new)?;
        let text = serde_json::to_vec_pretty(&new).map_err(disk)?;
        computer::save(&self.data.join("accounts.json"), &text).map_err(disk)?;
        *kept = new;
        Ok(done)
    }

    pub fn all(&self, agent: AgentKind) -> Vec<One> {
        lock(&self.kept)
            .all
            .iter()
            .filter(|o| o.agent == agent)
            .cloned()
            .collect()
    }

    /// None: the usual account. A task of one that was taken off the list never goes on with another by itself.
    pub fn find(&self, agent: AgentKind, id: &Id) -> Result<Option<One>, Problem> {
        if id.is_empty() {
            return Ok(None);
        }
        let kept = lock(&self.kept);
        let one = kept
            .all
            .iter()
            .find(|o| o.agent == agent && o.id == *id)
            .cloned();
        one.map(Some).ok_or_else(|| match kept.gone.iter().find(|o| o.id == *id) {
            Some(o) => problem(&format!("The account “{}” isn’t in the list anymore. Choose another one for this chat.", o.name), None),
            None => gone(),
        })
    }

    pub fn name(&self, agent: AgentKind, id: &Id) -> String {
        let kept = lock(&self.kept);
        if id.is_empty() {
            let own = kept
                .usual
                .iter()
                .find(|(a, _)| *a == agent)
                .map(|(_, n)| n.clone());
            return own.unwrap_or_else(|| USUAL.into());
        }
        let one = kept.all.iter().chain(&kept.gone).find(|o| o.id == *id);
        one.map_or_else(|| "An account".into(), |o| o.name.clone())
    }

    /// Where new work of this project goes.
    pub fn of_project(&self, agent: AgentKind, project: &Id) -> Id {
        let kept = lock(&self.kept);
        let mine = kept
            .projects
            .get(project)
            .into_iter()
            .flatten()
            .find(|(a, _)| *a == agent);
        mine.filter(|(_, id)| kept.all.iter().any(|o| o.id == *id))
            .map(|(_, id)| id.clone())
            .unwrap_or_default()
    }

    /// Changes when an agent with this account would start with something else.
    pub fn stamp(&self, agent: AgentKind, id: &Id) -> u64 {
        // Also when it's off the list: an agent that still runs with it ends then.
        self.find(agent, id)
            .map_or(9, |one| one.map_or(0, |o| 1 + u64::from(o.same)))
    }

    /// Looks for the accounts beside the usual ones, with the agents' own programs. `known`: what they said before.
    pub async fn look(&self, e: &Engine, agents: &mut [AgentInfo], known: &[AgentInfo]) {
        let mut asked = vec![];
        for one in KINDS.iter().flat_map(|k| self.all(*k)) {
            let env = agents::account_env(one.agent, &one.folder);
            let fake = e.fake;
            let found = agents
                .iter()
                .find(|a| a.kind == one.agent)
                .is_some_and(|a| a.found);
            asked.push(async move {
                // The test engine starts no other program, and one that isn't there says nothing.
                let there = found && one.folder.is_dir();
                let info = match (fake, e.resets.pretend()) {
                    (false, _) if there => Some(agents::check_one(one.agent, &env).await),
                    (true, Some(exe)) if there && one.agent == AgentKind::Codex => {
                        Some(agents::check_codex_at(exe, &env).await)
                    }
                    _ => None,
                };
                (one, info)
            });
        }
        // Each in its own time: one that doesn't answer doesn't hold up the others.
        let mut all: BTreeMap<Id, Account> = BTreeMap::new();
        let mut running = vec![];
        for ask in asked {
            running.push(Box::pin(ask));
        }
        for (one, info) in join(running).await {
            let old = known
                .iter()
                .find(|a| a.kind == one.agent)
                .and_then(|a| a.accounts.iter().find(|o| o.id == one.id));
            let mut account = self.shown(e, &one);
            if let Some(info) = info {
                (account.signed_in, account.models, account.limits) =
                    (info.signed_in, info.models, info.limits);
                account.resets = info.resets;
            } else if e.fake {
                (account.signed_in, account.limits) = (
                    Some(one.folder.join("signed-in").exists()),
                    crate::pretend::limits(None),
                );
            }
            if let Some(old) = old {
                account.signed_in = account.signed_in.or(old.signed_in);
                if account.models.is_empty() {
                    account.models = old.models.clone();
                }
                if account.limits.is_empty() && account.signed_in != Some(false) {
                    account.resets = old.resets.clone();
                }
                // A plan only tells it while the agent works.
                if account.limits.is_empty() || e.fake && e.resets.pretend().is_none() {
                    account.limits = old.limits.clone();
                }
            }
            all.insert(one.id.clone(), account);
        }
        self.put(agents, |one| all.remove(&one.id));
    }

    /// Gives every agent its list, with the names and the choices of now.
    fn put(&self, agents: &mut [AgentInfo], mut of: impl FnMut(&One) -> Option<Account>) {
        for a in agents.iter_mut().filter(|a| KINDS.contains(&a.kind)) {
            a.accounts = self.all(a.kind).iter().filter_map(&mut of).collect();
            a.usual = lock(&self.kept)
                .usual
                .iter()
                .find(|(k, _)| *k == a.kind)
                .map(|(_, n)| n.clone());
        }
    }

    fn shown(&self, e: &Engine, one: &One) -> Account {
        let kept = lock(&self.kept);
        let mine =
            |l: &Vec<(AgentKind, Id)>| l.iter().any(|(a, id)| *a == one.agent && *id == one.id);
        let projects = kept
            .projects
            .iter()
            .filter(|(_, l)| mine(l))
            .map(|(p, _)| p.clone())
            .collect();
        drop(kept);
        Account {
            id: one.id.clone(),
            name: one.name.clone(),
            folder: one.folder.to_string_lossy().into_owned(),
            ours: one.ours,
            signed_in: None,
            models: vec![],
            limits: vec![],
            resets: None,
            same: one.same,
            has: e.plugins.has(one.agent, &one.other()),
            projects,
        }
    }

    /// Shows what the list is now, without asking any program.
    fn show(&self, e: &Engine) -> Vec<AgentInfo> {
        // Gather folder and plugin information outside the hub lock.
        let mut list = e.hub.agents();
        self.put(&mut list, |one| Some(self.shown(e, one)));
        e.hub.update_agents(|agents| {
            for new in list.into_iter().filter(|a| KINDS.contains(&a.kind)) {
                let Some(live) = agents.iter_mut().find(|a| a.kind == new.kind) else {
                    continue;
                };
                let mut accounts = new.accounts;
                for now in &mut accounts {
                    if let Some(old) = live.accounts.iter_mut().find(|o| o.id == now.id) {
                        now.signed_in = old.signed_in;
                        now.models = std::mem::take(&mut old.models);
                        now.limits = std::mem::take(&mut old.limits);
                        now.resets = old.resets.take();
                    } else if e.fake {
                        (now.signed_in, now.limits) = (Some(false), crate::pretend::limits(None));
                    }
                }
                live.accounts = accounts;
                live.usual = new.usual;
            }
            true
        })
    }

    /// New limits that an agent told while it worked with this account.
    pub fn heard(&self, e: &Engine, agent: AgentKind, id: &Id, limits: &[Limit]) {
        e.hub.update_agents(|agents| {
            let Some(a) = agents.iter_mut().find(|a| a.kind == agent && a.found) else {
                return false;
            };
            if a.acp.as_ref().is_some_and(|p| !p.on || p.trouble.is_some()) {
                return false;
            }
            if id.is_empty() {
                if a.signed_in == Some(false) {
                    return false;
                }
                crate::known::report(&mut a.limits, limits);
            } else {
                let Some(one) = a.accounts.iter_mut().find(|o| o.id == *id) else {
                    return false;
                };
                if one.signed_in == Some(false) {
                    return false;
                }
                one.signed_in = Some(true);
                crate::known::report(&mut one.limits, limits);
            }
            true
        });
    }

    fn named(&self, agent: AgentKind, name: &str, but: Option<&Id>) -> Result<String, Problem> {
        let name: String = agents::one_line(name).chars().take(40).collect();
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(problem("Give this account a name, such as Work.", None));
        }
        let same = |n: &str| n.to_lowercase() == name.to_lowercase();
        let taken = self
            .all(agent)
            .iter()
            .any(|o| Some(&o.id) != but && same(&o.name));
        let usual = but.is_none_or(|b| !b.is_empty()) && same(&self.name(agent, &Id::new()));
        if taken || usual {
            return Err(problem("Another account already has this name.", None));
        }
        Ok(name)
    }

    fn add(
        &self,
        e: &Engine,
        agent: AgentKind,
        name: &str,
        folder: Option<String>,
        same: bool,
    ) -> Result<(), Problem> {
        if !KINDS.contains(&agent) {
            return Err(problem(
                "Only Claude Code and Codex can have more than one account here.",
                None,
            ));
        }
        let name = self.named(agent, name, None)?;
        let ours = folder.is_none();
        let folder = match folder {
            Some(folder) => {
                let folder = account_folder(&folder);
                if !folder.is_absolute() || !folder.is_dir() {
                    return Err(problem(
                        "This folder isn’t there. Choose the folder where that account keeps its settings.",
                        None,
                    ));
                }
                let usual = e
                    .plugins
                    .home(agent)
                    .is_some_and(|h| same_folder(&h, &folder));
                if usual {
                    return Err(problem(
                        "This is the folder of your usual account. Another account needs another folder.",
                        None,
                    ));
                }
                if KINDS
                    .iter()
                    .flat_map(|k| self.all(*k))
                    .any(|o| same_folder(&o.folder, &folder))
                {
                    return Err(problem("Another account already uses this folder.", None));
                }
                folder
            }
            None => {
                let plain: String = name
                    .to_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                let kind = if agent == AgentKind::Codex {
                    "codex"
                } else {
                    "claude"
                };
                let base = format!("{kind}-{}", plain.trim_matches('-'));
                let top = self.data.join("accounts");
                let free = (1..)
                    .map(|n| {
                        top.join(if n == 1 {
                            base.clone()
                        } else {
                            format!("{base}-{n}")
                        })
                    })
                    .find(|f| !f.exists());
                let folder = free.ok_or_else(gone)?;
                // Codex doesn't start when it isn't there.
                std::fs::create_dir_all(&folder).map_err(disk)?;
                folder
            }
        };
        self.change(|k| {
            k.all.push(One {
                id: time::new_id(),
                agent,
                name,
                folder,
                ours,
                same,
            });
            Ok(())
        })
    }

    fn set(
        &self,
        agent: AgentKind,
        id: &Id,
        name: Option<String>,
        same: Option<bool>,
    ) -> Result<(), Problem> {
        let name = name.map(|n| self.named(agent, &n, Some(id))).transpose()?;
        self.change(|k| {
            if id.is_empty() {
                if let Some(name) = name {
                    k.usual.retain(|(a, _)| *a != agent);
                    k.usual.push((agent, name));
                }
                return Ok(());
            }
            let one = k
                .all
                .iter_mut()
                .find(|o| o.agent == agent && o.id == *id)
                .ok_or_else(gone)?;
            one.name = name.unwrap_or(one.name.clone());
            one.same = same.unwrap_or(one.same);
            Ok(())
        })
    }

    fn remove(&self, e: &Engine, agent: AgentKind, id: &Id) -> Result<(), Problem> {
        if e.hub
            .tasks()
            .iter()
            .any(|t| t.agent == agent && t.account == *id && busy(t.state))
        {
            return Err(problem(
                "A task still works with this account. Stop it first, or wait until it’s done.",
                None,
            ));
        }
        self.change(|k| {
            let i = k
                .all
                .iter()
                .position(|o| o.agent == agent && o.id == *id)
                .ok_or_else(gone)?;
            let one = k.all.remove(i);
            k.gone.retain(|o| o.id != *id);
            k.gone.push(one);
            Ok(())
        })
    }

    fn back(&self, agent: AgentKind, id: &Id) -> Result<(), Problem> {
        self.change(|k| {
            let i = k.gone.iter().position(|o| o.agent == agent && o.id == *id);
            let one = k.gone.remove(i.ok_or_else(|| {
                problem(
                    "This account can’t be brought back anymore. Add it again.",
                    None,
                )
            })?);
            k.all.push(one);
            Ok(())
        })
    }

    /// Only one that is off the list, and only a folder that Savrion made.
    async fn wipe(&self, e: &Arc<Engine>, agent: AgentKind, id: &Id) -> Result<(), Problem> {
        let one = lock(&self.kept)
            .gone
            .iter()
            .find(|o| o.agent == agent && o.id == *id)
            .cloned()
            .ok_or_else(gone)?;
        let top = self.data.join("accounts");
        if !one.ours || one.folder.parent() != Some(&top) {
            return Err(problem(
                "Savrion didn’t make this folder, so it doesn’t delete it.",
                Some(one.folder.to_string_lossy().into_owned()),
            ));
        }
        if !e.fake && one.folder.is_dir() {
            // So that the sign-in ends at the company too. Without a connection the folder still goes.
            let _ = agents::sign_out(agent, &one.folder).await;
        }
        let folder = one.folder.clone();
        blocking(move || {
            // Only the links go, never what they lead to. `remove_dir_all` doesn't follow them either.
            match std::fs::remove_dir_all(&folder) {
                Err(e) if folder.exists() => Err(disk(e)),
                _ => Ok(()),
            }
        })
        .await?;
        self.change(|k| {
            k.gone.retain(|o| o.id != *id);
            Ok(())
        })
    }

    fn choose(&self, agent: AgentKind, project: &Id, id: &Id) -> Result<(), Problem> {
        self.find(agent, id)?;
        self.change(|k| {
            let mine = k.projects.entry(project.clone()).or_default();
            mine.retain(|(a, _)| *a != agent);
            if !id.is_empty() {
                mine.push((agent, id.clone()));
            }
            k.projects.retain(|_, l| !l.is_empty());
            Ok(())
        })
    }
}

/// All of them at the same time, in their order.
async fn join<T>(mut all: Vec<std::pin::Pin<Box<impl Future<Output = T>>>>) -> Vec<T> {
    let mut done: Vec<Option<T>> = all.iter().map(|_| None).collect();
    std::future::poll_fn(move |cx| {
        for (f, d) in all.iter_mut().zip(&mut done).filter(|(_, d)| d.is_none()) {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(cx) {
                *d = Some(v);
            }
        }
        match done.iter().all(Option::is_some) {
            true => std::task::Poll::Ready(done.drain(..).flatten().collect()),
            false => std::task::Poll::Pending,
        }
    })
    .await
}

pub fn call(e: &Arc<Engine>, call: Call, to: Asker) {
    let e = e.clone();
    tokio::spawn(async move { to.reply(answer(&e, call).await) });
}

async fn answer(e: &Arc<Engine>, call: Call) -> Result<Reply, Problem> {
    let all = &e.accounts;
    match call {
        Call::AccountAdd {
            agent,
            name,
            folder,
            same,
        } => all.add(e, agent, &name, folder, same)?,
        Call::AccountSet {
            agent,
            account,
            name,
            same,
        } => all.set(agent, &account, name, same)?,
        Call::AccountRemove { agent, account } => all.remove(e, agent, &account)?,
        Call::AccountBack { agent, account } => all.back(agent, &account)?,
        Call::AccountWipe { agent, account } => all.wipe(e, agent, &account).await?,
        Call::AccountUse {
            project,
            agent,
            account,
        } => all.choose(agent, &project, &account)?,
        _ => return Err(problem("This doesn’t work yet.", None)),
    }
    let e = e.clone();
    blocking(move || {
        Ok(Reply::Agents {
            agents: e.accounts.show(&e),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn account_folders_follow_unix_identity_and_preserve_the_exact_name() {
        let tmp = tempfile::tempdir().unwrap();
        let one = tmp.path().join("Office");
        std::fs::create_dir(&one).unwrap();
        for name in ["Office ", "Office\"", "Work\\Team", "Work/Team"] {
            let path = tmp.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            assert_eq!(account_folder(path.to_str().unwrap()), path);
        }
        let alias = tmp.path().join("alias");
        std::os::unix::fs::symlink(&one, &alias).unwrap();
        assert!(same_folder(&one, &alias));
        assert!(same_folder(&one, &one.join(".")));
        assert!(!same_folder(&one, &tmp.path().join("Office ")));
        assert!(!same_folder(
            &tmp.path().join("Work\\Team"),
            &tmp.path().join("Work/Team")
        ));
        let lower = tmp.path().join("office");
        let folded = lower.exists();
        if !folded {
            std::fs::create_dir(&lower).unwrap();
        }
        assert_eq!(same_folder(&one, &lower), folded);
    }

    #[test]
    fn a_project_never_uses_an_account_that_is_gone_and_a_task_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let all = Accounts::open(dir.path());
        let one = |id: &str, name: &str| One {
            id: id.into(),
            agent: AgentKind::Codex,
            name: name.into(),
            folder: dir.path().join(id),
            ours: true,
            same: false,
        };
        all.change(|k| {
            k.all.push(one("w", "Work"));
            Ok(())
        })
        .unwrap();
        let (p, w) = (Id::from("p"), Id::from("w"));
        all.choose(AgentKind::Codex, &p, &w).unwrap();
        assert!(
            all.choose(AgentKind::Claude, &p, &w).is_err(),
            "an account of another agent"
        );
        // Also after a restart.
        let all = Accounts::open(dir.path());
        assert_eq!(
            (
                all.of_project(AgentKind::Codex, &p),
                all.of_project(AgentKind::Claude, &p)
            ),
            (w.clone(), Id::new())
        );
        assert!(
            all.named(AgentKind::Codex, " work ", None).is_err()
                && all.named(AgentKind::Codex, "Work", Some(&w)).is_ok()
        );
        assert!(
            all.named(AgentKind::Codex, "usual account", None).is_err()
                && all.named(AgentKind::Codex, " ", None).is_err()
        );
        all.change(|k| {
            let one = k.all.remove(0);
            k.gone.push(one);
            Ok(())
        })
        .unwrap();
        assert_eq!(all.of_project(AgentKind::Codex, &p), "");
        assert!(
            all.find(AgentKind::Codex, &w)
                .err()
                .unwrap()
                .text
                .contains("“Work”")
        );
        all.back(AgentKind::Codex, &w).unwrap();
        assert_eq!(
            all.of_project(AgentKind::Codex, &p),
            w,
            "its projects come back too"
        );
    }
}
