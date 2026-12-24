//! Tasks that run somewhere else: the user's other computers and the cloud of an agent. How to get there and how an agent
//! talks from there is in `crates/agents/src/there.rs`. Here is the list of computers, and what a task there can't do.
//!
//! Such a task has a folder on this computer too, as a chat without a project has, and it stays empty and hidden. What
//! Savrion does with files (Undo, changes, checks, a terminal) would look at that folder and say something that isn't
//! true, so all of it is refused here in plain words.

use crate::allow::{self, Judged};
use crate::engine::{Asker, Engine, blocking, disk};
use crate::hub::lock;
use crate::{problem, time};
use agents::there::{self, Address, Way, Why};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// How many folders of a computer are remembered.
const FOLDERS: usize = 8;

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    all: Vec<Computer>,
}

pub struct Computers {
    file: PathBuf,
    kept: Mutex<Kept>,
}

impl Computers {
    pub fn open(data: &Path) -> Self {
        let file = data.join("computers.json");
        let kept = Mutex::new(computer::load(&file).unwrap_or_default());
        Self { file, kept }
    }

    fn change<T>(
        &self,
        how: impl FnOnce(&mut Vec<Computer>) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let mut kept = lock(&self.kept);
        let mut new = kept.clone();
        let made = how(&mut new.all)?;
        let bytes = serde_json::to_vec_pretty(&new).map_err(disk)?;
        computer::save(&self.file, &bytes).map_err(disk)?;
        *kept = new;
        Ok(made)
    }

    fn all(&self) -> Vec<Computer> {
        lock(&self.kept).all.clone()
    }

    fn find(&self, id: &str) -> Result<Computer, Problem> {
        let all = lock(&self.kept);
        let one = all.all.iter().find(|c| c.id == id).cloned();
        one.ok_or_else(|| {
            problem(
                "This computer isn't in your list anymore. Add it again in Settings, Agents and models, Other computers, with the same address.",
                None,
            )
        })
    }

    pub fn add(&self, kind: SpotKind, name: &str, address: &str) -> Result<Id, Problem> {
        let address = clean(kind, address)?;
        let name = called(name, &address)?;
        self.change(|all| {
            free(all, None, kind, &name, &address)?;
            // The same address gets the same id, so the tasks of one that was removed find it again.
            let own = match kind {
                SpotKind::Wsl => format!("wsl:{address}"),
                _ => format!("ssh:{address}"),
            };
            let id = match all.iter().any(|c| c.id == own) {
                true => time::new_id(),
                false => own,
            };
            all.push(Computer {
                id: id.clone(),
                kind,
                name,
                address,
                folders: vec![],
                seen: None,
                problem: None,
                why: None,
            });
            Ok(id)
        })
    }

    pub fn set(&self, id: &str, name: &str, address: &str) -> Result<(), Problem> {
        let kind = self.find(id)?.kind;
        let address = clean(kind, address)?;
        let name = called(name, &address)?;
        self.change(|all| {
            free(all, Some(id), kind, &name, &address)?;
            let one = all.iter_mut().find(|c| c.id == id);
            let Some(one) = one else { return Ok(()) };
            if one.address != address {
                // What was found belongs to the other one.
                (one.seen, one.problem, one.why) = (None, None, None);
            }
            (one.name, one.address) = (name, address);
            Ok(())
        })
    }

    pub fn remove(&self, id: &str) -> Result<(), Problem> {
        self.change(|all| {
            all.retain(|c| c.id != id);
            Ok(())
        })
    }

    fn used(&self, id: &str, folder: &str) -> Result<(), Problem> {
        self.change(|all| {
            if let Some(one) = all.iter_mut().find(|c| c.id == id) {
                one.folders.retain(|f| f != folder);
                one.folders.insert(0, folder.into());
                one.folders.truncate(FOLDERS);
            }
            Ok(())
        })
    }
}

fn clean(kind: SpotKind, address: &str) -> Result<String, Problem> {
    let no = |text: &str| Err(problem(text, None));
    match kind {
        SpotKind::Ssh => match Address::read(address) {
            Some(address) => Ok(address.text()),
            None => no(
                "This isn't an address that Savrion can use. Type it like name@computer, or the name that you gave it in \
                 your ssh settings.",
            ),
        },
        SpotKind::Wsl if there::is_linux_name(address) => Ok(address.into()),
        SpotKind::Wsl => no("This isn't the name of a Linux in WSL."),
        SpotKind::Cloud => no("The cloud isn't a computer to add."),
    }
}

/// Without a name it's called as its address.
fn called(name: &str, address: &str) -> Result<String, Problem> {
    let name = agents::one_line(name);
    if name.chars().count() > 60 {
        return Err(problem(
            "Give the computer a name of 60 letters at most.",
            None,
        ));
    }
    let short = address.rsplit('@').next().unwrap_or(address);
    Ok(if name.is_empty() { short.into() } else { name })
}

fn free(
    all: &[Computer],
    but: Option<&str>,
    kind: SpotKind,
    name: &str,
    address: &str,
) -> Result<(), Problem> {
    let others = || all.iter().filter(|c| Some(c.id.as_str()) != but);
    if others().any(|c| c.kind == kind && c.address == address) {
        return Err(problem("This computer is in your list already.", None));
    }
    if others().any(|c| c.name.to_lowercase() == name.to_lowercase()) {
        return Err(problem("There is a computer with this name already.", None));
    }
    Ok(())
}

fn way(of: &Computer) -> Result<Way, Problem> {
    let way = match of.kind {
        SpotKind::Ssh => Address::read(&of.address).map(Way::Ssh),
        // The file could have been changed by somebody else.
        SpotKind::Wsl if there::is_linux_name(&of.address) => Some(Way::Wsl(of.address.clone())),
        _ => None,
    };
    way.ok_or_else(|| {
        let text = format!(
            "The address of {} isn't right. Change it in Settings, Agents and models, Other computers.",
            of.name
        );
        problem(&text, None)
    })
}

/// Tests put a made-up `ssh` here. Only with `--fake`, so nothing can lead a real task to another program.
fn pretend(e: &Engine) -> Option<PathBuf> {
    std::env::var_os("SAVRION_FAKE_SSH")
        .filter(|_| e.fake)
        .map(PathBuf::from)
}

/// Where the agent of this task has to start.
pub fn at(e: &Engine, spot: &Spot) -> Result<there::Spot, Problem> {
    if spot.kind == SpotKind::Cloud {
        let folder = Some(&spot.folder).filter(|f| !f.is_empty());
        return Ok(there::Spot::Cloud {
            folder: folder.map(PathBuf::from),
        });
    }
    let one = e.computers.find(&spot.on)?;
    Ok(there::Spot::There(there::There {
        way: way(&one)?,
        name: one.name,
        folder: spot.folder.clone(),
        program: pretend(e),
    }))
}

pub fn call(e: &Arc<Engine>, call: Call, to: Asker) {
    use Call::*;
    let e = e.clone();
    // The page that shows them is open with every other call.
    let look = !matches!(call, ComputersRead { look: false });
    tokio::spawn(async move {
        let done = match call {
            TaskStartAt { .. } => return to.reply(blocking(move || start(&e, call)).await),
            ComputersRead { .. } => Ok(()),
            ComputerAdd {
                kind,
                name,
                address,
            } => e.computers.add(kind, &name, &address).map(drop),
            ComputerChange { id, name, address } => e.computers.set(&id, &name, &address),
            ComputerRemove { id } => e.computers.remove(&id),
            ComputerCheck { id } => check(&e, &id).await,
            ComputerFolders { id, folder } => return to.reply(folders(&e, &id, &folder).await),
            _ => Err(problem("This doesn't work yet.", None)),
        };
        to.reply(match done {
            Ok(()) => Ok(Reply::Computers {
                computers: show(&e, look).await,
            }),
            Err(p) => Err(p),
        });
    });
}

async fn show(e: &Engine, look: bool) -> protocol::Computers {
    let all = e.computers.all();
    let known = |name: &String| {
        all.iter()
            .any(|c| c.kind == SpotKind::Wsl && c.address == *name)
    };
    // It starts a program, so only for the page that shows them. A test never asks the real WSL.
    let linuxes = if e.fake || !look {
        vec![]
    } else {
        there::linuxes(None).await
    };
    let linuxes = linuxes.into_iter().filter(|l| !known(l)).collect();
    let ssh = Way::Ssh(Address {
        user: None,
        host: "x".into(),
        port: None,
    });
    let agents = e.hub.agents().into_iter();
    let cloud = agents.filter(can_cloud).map(|a| a.kind).collect();
    protocol::Computers {
        linuxes,
        ssh: pretend(e).is_some() || ssh.program().is_some(),
        cloud,
        all,
    }
}

/// Only Codex, and only one that has it in the way that Savrion uses. Claude Code has a cloud too, but no program can
/// start work there or follow it.
fn can_cloud(a: &AgentInfo) -> bool {
    a.kind == AgentKind::Codex && a.version.as_deref().is_some_and(agents::has_cloud)
}

async fn check(e: &Engine, id: &str) -> Result<(), Problem> {
    let one = e.computers.find(id)?;
    let found = match way(&one) {
        Ok(way) => there::look(&way, &one.name, pretend(e).as_deref()).await,
        Err(p) => Err((Why::Unknown, p)),
    };
    let reason = |why: Why| match why {
        Why::NewKey => Some(ComputerWhy::NewKey),
        Why::OtherKey => Some(ComputerWhy::OtherKey),
        Why::WantsKey => Some(ComputerWhy::WantsKey),
        Why::NoName => Some(ComputerWhy::NoName),
        Why::NoAnswer => Some(ComputerWhy::NoAnswer),
        Why::NoShell => Some(ComputerWhy::NoShell),
        Why::HungUp | Why::Unknown => None,
    };
    e.computers.change(|all| {
        // It can have another address by now, and then this says nothing about it.
        let same = |c: &&mut Computer| c.id == id && c.address == one.address;
        let Some(kept) = all.iter_mut().find(same) else {
            return Ok(());
        };
        match found {
            Ok(seen) => {
                let agents = seen.agents.into_iter();
                let agents = agents.map(|(agent, version)| ComputerAgent { agent, version });
                kept.seen = Some(ComputerSeen {
                    system: if seen.system == "Darwin" {
                        "Mac".into()
                    } else {
                        seen.system
                    },
                    agents: agents.collect(),
                    at: time::now(),
                });
                (kept.problem, kept.why) = (None, None);
            }
            // What was seen before stays: it's only not there now.
            Err((why, p)) => (kept.problem, kept.why) = (Some(p.text), reason(why)),
        }
        Ok(())
    })
}

async fn folders(e: &Engine, id: &str, folder: &str) -> Result<Reply, Problem> {
    let one = e.computers.find(id)?;
    let (folder, inside) =
        there::folders(&way(&one)?, &one.name, pretend(e).as_deref(), folder).await?;
    Ok(Reply::ComputerFolders {
        folders: protocol::ComputerFolders { folder, inside },
    })
}

/// The way to OpenRouter begins on this computer: see `connect::way`.
pub(crate) const NOT_THERE: &str = "This task works on another computer, and the models of OpenRouter only work here. \
                                    Choose another model.";

fn start(e: &Arc<Engine>, call: Call) -> Result<Reply, Problem> {
    if let Some(task) = e.started(&call)? {
        return Ok(Reply::Task { task });
    }
    let Call::TaskStartAt {
        on,
        folder,
        text,
        files,
        agent,
        model,
        effort,
        setting,
        account,
        send,
    } = call
    else {
        return Err(problem("This isn't a new task.", None));
    };
    let no = |text: &str| Err(problem(text, None));
    if model.as_deref().is_some_and(crate::connect::through) {
        return no(NOT_THERE);
    }
    let spot = if on.is_empty() {
        if !e
            .hub
            .agents()
            .iter()
            .any(|a| a.kind == agent && (can_cloud(a) || e.fake))
        {
            return no(
                "This agent can't work in the cloud from here. Codex can, from version 0.175.",
            );
        }
        if !folder.is_empty() {
            on_github(e, &folder)?;
        }
        Spot {
            on,
            kind: SpotKind::Cloud,
            name: "Cloud".into(),
            folder,
        }
    } else {
        let one = e.computers.find(&on)?;
        if !folder.starts_with('/') || folder.contains(|c: char| c.is_control()) {
            return no("Choose a folder on that computer first.");
        }
        if !matches!(agent, AgentKind::Claude | AgentKind::Codex) {
            return no("This agent can't work on another computer yet. Claude Code and Codex can.");
        }
        if let Some(p) = asks_nothing(agent, setting) {
            return Err(p);
        }
        e.computers.used(&on, &folder)?;
        Spot {
            on,
            kind: one.kind,
            name: one.name,
            folder,
        }
    };
    // An account of here means nothing on another computer: its own sign-in counts there.
    let account = account
        .filter(|_| spot.kind == SpotKind::Cloud)
        .or_else(|| Some(String::new()));
    let call = Call::TaskStart {
        project: String::new(),
        text,
        files,
        agent,
        model,
        effort,
        setting,
        works: None,
        subagent_model: None,
        after_plan: None,
        account,
        send,
        from: None,
    };
    e.start_in(call, None, None, None, Some(spot))
}

/// The cloud gets the code from there, and nothing from this computer.
fn on_github(e: &Engine, folder: &str) -> Result<(), Problem> {
    let project = e.hub.project(&crate::engine::project_id(folder));
    let project = project.ok_or_else(|| problem("This project is gone.", None))?;
    e.pulls.place(e, &project).map(drop).map_err(|p| {
        let text = "The cloud gets the code from GitHub, and this project isn't there. Put it on GitHub first, or choose \
                    This computer.";
        problem(text, p.detail)
    })
}

/// Codex can't hold a step on another computer until the user said yes.
fn asks_nothing(agent: AgentKind, setting: Setting) -> Option<Problem> {
    (agent == AgentKind::Codex && setting == Setting::AskMe).then(|| {
        problem(
            "Codex can't ask you before a step when it works on another computer. Choose Plan first, Automatic or Full \
             access.",
            None,
        )
    })
}

/// Why a task that runs somewhere else can't do this. None: it can, or it runs here.
pub fn refuses(e: &Engine, call: &Call) -> Option<Problem> {
    use Call::*;
    let (task, text) = match call {
        TaskSet {
            task,
            setting: Some(setting),
            ..
        } => {
            let task = e.hub.task(task)?;
            let there = task.spot.as_ref()?.kind != SpotKind::Cloud;
            return asks_nothing(task.agent, *setting).filter(|_| there);
        }
        TaskPlace { task, .. } => (
            task,
            "This task runs somewhere else, so it can't move to a folder here. Start a new task.",
        ),
        TaskMove { task, .. } => (
            task,
            "This task runs somewhere else, so it can't go on with another agent yet.",
        ),
        TaskBack { task, .. } | TaskBackLook { task, .. } | TaskBackUndo { task, .. } => (
            task,
            "This task runs somewhere else, so Savrion can't take it back to an earlier message.",
        ),
        TaskBranch { task, .. } => (
            task,
            "This task runs somewhere else, so it can't be branched yet.",
        ),
        TaskUndo { task, .. } | TaskRestore { task, .. } => (
            task,
            "This task runs somewhere else, so Savrion has no earlier version of its files.",
        ),
        TaskCommitDraft { task, .. } | TaskCommit { task, .. } | TaskSave { task, .. } => (
            task,
            "The files of this task are somewhere else. Ask the agent to commit them.",
        ),
        TaskMerge { task, .. }
        | TaskPull { task, .. }
        | TaskPush { task, .. }
        | TaskSolve { task, .. } => (
            task,
            "The files of this task are somewhere else. Ask the agent to make a pull request.",
        ),
        TaskChecksRun { task, .. } | TaskSetupRun { task, .. } => (
            task,
            "This task runs somewhere else, and Savrion only runs checks on this computer. Ask the agent to run them.",
        ),
        // A copy of its chat, or another agent, would start here and look at files of this computer.
        AsideAsk { task, .. } => (
            task,
            "This task runs somewhere else, so nothing can be asked on the side yet. Ask it in the chat.",
        ),
        TaskReview { task, .. } | TaskCommitWrite { task, .. } => (
            task,
            "The files of this task are somewhere else, so an agent here can't look at them. Ask in the chat.",
        ),
        TaskText { task, .. }
        | TaskDocument { task, .. }
        | TaskFileWatch { task, .. }
        | TaskWrite { task, .. }
        | TaskMake { task, .. }
        | TaskRename { task, .. }
        | TaskRemove { task, .. }
        | TaskRemoveUndo { task, .. }
        | TaskSearch { task, .. } => (
            task,
            "The files of this task are somewhere else, so you can't open or change them here. Ask the agent.",
        ),
        TermOpen { task, .. } | TaskTerminal { task, .. } => (
            task,
            "The terminal of Savrion is on this computer, and this task runs somewhere else.",
        ),
        _ => return None,
    };
    e.hub.task(task)?.spot.map(|_| problem(text, None))
}

/// Like `allow::judge`, without looking at a file: they are on another computer. What can't be known makes it ask, and
/// "always allow" isn't offered, because that is about the files of a folder here.
pub fn judge(
    copy: &Path,
    agent: AgentKind,
    step: &Step,
    place: agents::Place,
    secret: impl FnOnce(&str) -> bool,
) -> Judged {
    let mut named = step.clone();
    if step.kind == StepKind::Edit && place == agents::Place::Inside {
        // Its name says if it's something that runs later or holds a key.
        named.file = Some(step.title.clone());
    }
    let mut j = allow::judge(
        (copy, WorksIn::Alone),
        agent,
        &named,
        place,
        |_| false,
        secret,
    );
    j.never("The files are on another computer, so Savrion asks each time.");
    j
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> (tempfile::TempDir, Computers) {
        let dir = tempfile::tempdir().unwrap();
        let list = Computers::open(dir.path());
        (dir, list)
    }

    #[test]
    fn a_computer_is_kept_and_its_tasks_find_it_again() {
        let (dir, list) = list();
        let id = list
            .add(SpotKind::Ssh, "", "ssh -p 2222 me@studio")
            .unwrap();
        assert_eq!(list.all()[0].name, "studio:2222");
        assert_eq!(list.all()[0].address, "me@studio:2222");
        list.set(&id, "Studio", "me@studio:2222").unwrap();
        list.used(&id, "/home/me/a").unwrap();
        list.used(&id, "/home/me/b").unwrap();
        list.used(&id, "/home/me/a").unwrap();
        let again = Computers::open(dir.path());
        assert_eq!(again.all(), list.all());
        assert_eq!(again.all()[0].folders, ["/home/me/a", "/home/me/b"]);
        again.remove(&id).unwrap();
        assert!(again.find(&id).is_err());
        assert_eq!(
            again
                .add(SpotKind::Ssh, "Studio", "me@studio:2222")
                .unwrap(),
            id
        );
    }

    #[test]
    fn a_bad_address_or_a_double_one_is_refused() {
        let (_dir, list) = list();
        for bad in ["", "-oProxyCommand=x", "me@-x", "a b", "a;b"] {
            assert!(list.add(SpotKind::Ssh, "x", bad).is_err(), "{bad}");
        }
        assert!(list.add(SpotKind::Wsl, "x", "-x").is_err());
        assert!(list.add(SpotKind::Cloud, "x", "x").is_err());
        list.add(SpotKind::Ssh, "Studio", "me@studio").unwrap();
        assert!(list.add(SpotKind::Ssh, "Other", "me@studio").is_err());
        assert!(list.add(SpotKind::Ssh, "studio", "me@else").is_err());
        assert_eq!(list.all().len(), 1);
    }

    #[test]
    fn another_address_forgets_what_was_found() {
        let (_dir, list) = list();
        let id = list.add(SpotKind::Ssh, "Studio", "studio").unwrap();
        let problem = |all: &mut Vec<Computer>| {
            all[0].problem = Some("off".into());
            Ok(())
        };
        list.change(problem).unwrap();
        list.set(&id, "Mac", "studio").unwrap();
        assert!(list.all()[0].problem.is_some());
        list.set(&id, "Mac", "mac").unwrap();
        assert_eq!(list.all()[0].problem, None);
        assert_eq!(list.all()[0].id, id);
    }

    fn step(kind: StepKind, title: &str) -> Step {
        Step {
            id: "1".into(),
            kind,
            title: title.into(),
            why: None,
            file: None,
            diff: None,
            more: vec![],
        }
    }

    #[test]
    fn steps_there_are_judged_without_a_file_here() {
        let judge = |kind, title: &str, place| {
            super::judge(
                Path::new(""),
                AgentKind::Claude,
                &step(kind, title),
                place,
                |_| false,
            )
        };
        use agents::Place::*;
        assert!(judge(StepKind::Edit, "src/a.js", Inside).risk.is_none());
        for (title, place) in [
            (".env", Inside),
            ("/etc/hosts", Outside),
            (".git/config", Git),
            ("a", Unknown),
        ] {
            assert!(
                judge(StepKind::Edit, title, place).risk.is_some(),
                "{title}"
            );
        }
        assert!(judge(StepKind::Command, "rm -rf /", Unknown).risk.is_some());
        assert!(judge(StepKind::Edit, "src/a.js", Inside).offer.is_err());
    }

    #[test]
    fn codex_there_never_pretends_to_ask() {
        assert!(asks_nothing(AgentKind::Codex, Setting::AskMe).is_some());
        assert!(asks_nothing(AgentKind::Codex, Setting::Automatic).is_none());
        assert!(asks_nothing(AgentKind::Claude, Setting::AskMe).is_none());
    }
}
