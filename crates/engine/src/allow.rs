//! What agents may do without a question, because the user said so on one: "always allow". And what Automatic lets go.
//!
//! `judge` says both about one step, at the moment it's asked. An offer holds everything that decides what the step does:
//! the exact text, the folder, the shell, and a mark of each file behind it, such as package.json. A rule is an offer the
//! user said yes to, and it counts only for a step whose offer is the same down to the last letter. So what isn't
//! understood can't slip through: it makes another offer, or none, and then the step asks.
//!
//! Rules live in our data and in memory. Nothing an agent writes is ever read as one.

use crate::commands::gone::{Gone, Here, gone};
use crate::commands::plain::{self, Plain};
use crate::commands::{self, Reading, Shell, Why};
use crate::hub::lock;
use crate::{problem, time};
use agents::Place;
use protocol::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const VALUE: Why = "It has a value from a .env file in it.";
const ADDRESS: Why = "The address can carry text from your project to that site.";
const ODD: Why = "Savrion can’t tell which site this is.";
const TERMINAL: Why = "Anything you typed can be in a terminal.";
const TOOL: Why = "Savrion can’t see what a tool does.";
const PAID: Why = "It costs money with your key.";
const OWN_GIT: Why = "It changes Git in your own folder.";
const WIDE: Why = "It deletes more than one file in your own folder.";
const LOST: Why = "Git leaves this file out, so Undo can’t bring it back.";
const MOVING: Why = "A file behind this command changed just now.";

/// What a yes from now on would cover.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub kind: AllowKind,
    pub text: String,
    /// A yes for a copy says nothing about the user's own folder, and the other way around.
    works: WorksIn,
    /// The shells that would read it, where it runs and what else it was given.
    shells: Vec<Shell>,
    more: Vec<String>,
    /// For each file behind the command a mark of what is in it. None: it isn't there.
    seals: BTreeMap<String, Option<String>>,
}

impl Offer {
    pub fn files(&self) -> impl Iterator<Item = &String> {
        self.seals.keys()
    }
}

#[derive(Debug)]
pub struct Judged {
    /// Why Automatic asks. None: it goes.
    pub risk: Option<Why>,
    /// Or why this can't be allowed from now on.
    pub offer: Result<Offer, Why>,
    /// For the user: what the script in package.json runs.
    pub runs: Option<String>,
    pub code: bool,
    /// As in `Reading`.
    git: bool,
    wide: bool,
    touches: BTreeSet<String>,
}

impl Judged {
    /// The user can say yes to this, but not from now on.
    pub fn never(&mut self, why: Why) {
        self.offer = Err(why);
    }

    fn no(why: Why) -> Self {
        Self {
            risk: Some(why),
            offer: Err(why),
            runs: None,
            code: false,
            git: false,
            wide: false,
            touches: BTreeSet::new(),
        }
    }

    fn yes(kind: AllowKind, text: &str) -> Self {
        Self {
            risk: None,
            offer: Ok(Offer {
                kind,
                text: text.into(),
                works: WorksIn::Copy,
                shells: vec![],
                more: vec![],
                seals: BTreeMap::new(),
            }),
            ..Self::no(MOVING)
        }
    }
}

/// `ignored`: whether Git leaves this file out. `secret`: whether the text has a value of a `.env` file.
/// `copy` is the folder where the task works, also when that's the user's own.
pub fn judge(
    (copy, works): (&Path, WorksIn),
    agent: AgentKind,
    step: &Step,
    place: Place,
    ignored: impl Fn(&str) -> bool,
    secret: impl FnOnce(&str) -> bool,
) -> Judged {
    let mut j = look(copy, agent, step, place, &ignored, secret);
    if works == WorksIn::Folder && j.risk.is_none() && step.kind == StepKind::Command {
        j.risk = if j.git {
            Some(OWN_GIT)
        } else {
            // What it clearly deletes is moved aside when Undo can't bring it back, see `task/rescue.rs`.
            let gone = deletes(copy, agent, step);
            // `raw/*.mov` touches what is in `raw`.
            let goes = |f: &String| {
                let paths = gone.paths.iter().map(|p| p.path.as_str());
                let mut paths = paths.chain(gone.finds.iter().map(|f| f.root.as_str()));
                paths.any(|p| p == f || p.starts_with(&format!("{f}/")))
            };
            let mut rest = j.touches.iter().filter(|f| !goes(f));
            match !gone.unread.is_empty() || gone.nothing() {
                true if j.wide => Some(WIDE),
                _ => rest.any(|f| ignored(f)).then_some(LOST),
            }
        };
    }
    if let Ok(offer) = &mut j.offer {
        offer.works = works;
    }
    j
}

fn look(
    copy: &Path,
    agent: AgentKind,
    step: &Step,
    place: Place,
    ignored: &impl Fn(&str) -> bool,
    secret: impl FnOnce(&str) -> bool,
) -> Judged {
    let file = step.file.as_deref();
    match step.kind {
        // The user's own rules never cover reading: it goes by itself where it's fine.
        StepKind::Read => Judged {
            risk: commands::keys(file.unwrap_or(&step.title)).then_some(commands::KEYS),
            ..Judged::no(commands::KEYS)
        },
        StepKind::Edit => match (place, file) {
            (Place::Git, _) => Judged::no(commands::GIT),
            (Place::Outside, _) => Judged::no(commands::OUTSIDE),
            (Place::Unknown, _) | (_, None) => Judged::no(commands::PLACE),
            (Place::Inside, Some(f)) => {
                if commands::keys(f) {
                    Judged::no(commands::KEYS)
                } else if commands::runs_later(f) {
                    Judged::no(commands::LATER)
                } else if commands::unseen(f) || ignored(f) {
                    Judged::no(commands::UNSEEN)
                } else if step.more.iter().any(|m| !known(m)) {
                    Judged::no(commands::EXTRA)
                } else {
                    Judged::yes(AllowKind::Edits, "")
                }
            }
        },
        StepKind::Command => command(copy, agent, step, secret),
        StepKind::Web => web(step),
        StepKind::Page if place == Place::Outside => Judged::no(TERMINAL),
        StepKind::Page => Judged::yes(AllowKind::Page, ""),
        StepKind::Make => Judged::no(PAID),
        StepKind::Tool | StepKind::Picture | StepKind::Plan => Judged::no(TOOL),
    }
}

/// Which shells could read the command. With more than one, all of them have to agree.
fn shells(agent: AgentKind, step: &Step) -> Vec<Shell> {
    match agent {
        // These adapters can explicitly select PowerShell even on a Unix host.
        AgentKind::Claude | AgentKind::Acp(_) | AgentKind::OpenCode | AgentKind::Fake
            if step.more.iter().any(|m| m == agents::POWERSHELL) =>
        {
            vec![Shell::PowerShell]
        }
        _ if !cfg!(windows) => vec![Shell::Bash],
        AgentKind::Codex | AgentKind::OpenCode => vec![Shell::PowerShell],
        AgentKind::Claude => vec![Shell::Bash],
        AgentKind::Fake | AgentKind::Acp(_) => vec![Shell::Bash, Shell::PowerShell],
    }
}

/// What an agent's program says with a step that changes nothing about what it does.
fn known(line: &str) -> bool {
    line == agents::POWERSHELL
        || line == "Goes on in the background."
        || folder(line).is_some()
        || line.starts_with("In the folder ")
        || line == "Without the user's PowerShell profile."
        || line == "Runs the user's PowerShell profile first."
        // The same from Codex off Windows (agents/src/codex.rs `input_line`).
        || line == "Without the user's shell profile."
        || line == "Runs the user's shell profile first."
        || passing(line)
}

fn folder(line: &str) -> Option<&str> {
    line.strip_prefix("Runs in ")?.strip_suffix('.')
}

/// The same, and it can be different each time.
fn passing(line: &str) -> bool {
    line.starts_with("Stops after ")
        || line.starts_with("Time limit: ")
        || line.starts_with("The model says: ")
        || line.starts_with("Part of a script of the model. Codex doesn't tell ")
        || line.starts_with("Codex didn't tell whether the model gave it more")
}

/// What a command clearly deletes. `copy`: the folder where the task works.
pub fn deletes(copy: &Path, agent: AgentKind, step: &Step) -> Gone {
    let folder = step.more.iter().find_map(|m| folder(m)).unwrap_or_default();
    let mut all: Vec<Gone> = shells(agent, step)
        .into_iter()
        .map(|s| gone(&step.title, s, folder, &Here(copy)))
        .collect();
    // Only the test agent has two, and then one of them is right.
    let clear = |g: &Gone| !g.nothing() && g.unread.is_empty();
    let at = all.iter().position(clear);
    let at = at.or_else(|| all.iter().position(|g| !g.nothing()));
    let at = at.unwrap_or(0);
    all.swap_remove(at)
}

/// If a command clearly only reads, and the files it names: with a `/` at the end all in a folder that it deletes.
pub fn plain(copy: &Path, agent: AgentKind, step: &Step) -> Plain {
    let folder = step.more.iter().find_map(|m| folder(m)).unwrap_or_default();
    let mut all: Vec<Plain> = shells(agent, step)
        .into_iter()
        .map(|s| plain::plain(&step.title, s, folder))
        .collect();
    // Only the test agent has two, and then one of them is right.
    let at = all.iter().position(|p| !p.reads).unwrap_or(0);
    let mut plain = all.swap_remove(at);
    if !plain.reads {
        let gone = deletes(copy, agent, step).paths.into_iter();
        let names = gone.map(|d| d.path.trim_end_matches('/').to_string());
        for name in names.filter(|n| !n.is_empty() && !n.contains(['*', '?'])) {
            plain.names.push(format!("{name}/"));
            plain.names.push(name);
        }
    }
    plain
}

fn command(
    copy: &Path,
    agent: AgentKind,
    step: &Step,
    secret: impl FnOnce(&str) -> bool,
) -> Judged {
    if step.more.iter().any(|m| !known(m)) {
        return Judged::no(commands::EXTRA);
    }
    let folder = step.more.iter().find_map(|m| folder(m));
    let shells = shells(agent, step);
    let read = || -> Vec<Reading> {
        let one = |s: &Shell| commands::read(copy, &step.title, *s, folder.unwrap_or_default());
        shells.iter().map(one).collect()
    };
    let all = read();
    let first = |f: fn(&Reading) -> Option<Why>| all.iter().find_map(f);
    let files: BTreeSet<&String> = all.iter().flat_map(|r| &r.seals).collect();
    let offer = match first(|r| r.never) {
        Some(why) => Err(why),
        None if secret(&step.title) => Err(VALUE),
        None => match seals(copy, files) {
            // Read once more, so that the marks are of what was read.
            Some(seals) if read() == all => Ok(Offer {
                kind: AllowKind::Command,
                text: step.title.clone(),
                works: WorksIn::Copy,
                shells,
                more: step.more.iter().filter(|m| !passing(m)).cloned().collect(),
                seals,
            }),
            _ => Err(MOVING),
        },
    };
    Judged {
        risk: first(|r| r.risk),
        offer,
        runs: all.iter().find_map(|r| r.runs.clone()),
        code: all.iter().any(|r| r.code),
        git: all.iter().any(|r| r.git),
        wide: all.iter().any(|r| r.wide),
        touches: all.iter().flat_map(|r| r.touches.clone()).collect(),
    }
}

/// None: one of them can't be read, or leads out of the copy.
fn seals(copy: &Path, files: BTreeSet<&String>) -> Option<BTreeMap<String, Option<String>>> {
    let one = |f: &String| {
        let fine = f == ".git/config" || agents::place(copy, f) == Place::Inside;
        let mark = match std::fs::read(copy.join(f)) {
            _ if !fine => return None,
            Ok(bytes) => Some(
                Sha256::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return None,
        };
        Some((f.clone(), mark))
    };
    files.into_iter().map(one).collect()
}

fn web(step: &Step) -> Judged {
    let text = step.title.trim();
    if step
        .more
        .iter()
        .any(|m| !m.starts_with("Only on: ") && !m.starts_with("Not on: "))
    {
        return Judged::no(commands::EXTRA);
    }
    let low = text.to_lowercase();
    let scheme = low.split_once(':').is_some_and(|(s, rest)| {
        !s.contains(' ') && !rest.starts_with(' ') && s.chars().all(|c| c.is_ascii_alphanumeric())
    });
    if !text.contains("://") && !scheme && !low.starts_with("http") && !low.starts_with("//") {
        return Judged::yes(AllowKind::Search, "");
    }
    // Only a plain name: no sign-in in it, no port, no other letters.
    let host = text.strip_prefix("https://").map(|r| {
        let end = r.find(['/', '?', '#']).unwrap_or(r.len());
        &r[..end]
    });
    let plain = |h: &&str| {
        h.contains('.')
            && !h.starts_with('.')
            && !h.ends_with('.')
            && h.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-.".contains(c))
            && h.rsplit('.')
                .next()
                .is_some_and(|t| t.chars().all(|c| c.is_ascii_lowercase()))
            && !text.contains(['\\', '\n', '\t', '\r'])
    };
    match host.filter(plain) {
        Some(host) => Judged {
            risk: Some(ADDRESS),
            ..Judged::yes(AllowKind::Site, host)
        },
        None => Judged::no(ODD),
    }
}

/// Puts the answers for later in a question, or why there are none. Gives what a yes covers, with a line for the list.
pub fn words(
    q: &mut Question,
    steps: &[(Step, Place)],
    judged: Vec<Judged>,
    setting: Setting,
    works: WorksIn,
    project: Option<&str>,
) -> Option<Vec<(Offer, Option<String>)>> {
    use AllowKind::*;
    let part = q.parts.first_mut()?;
    let risk = judged.iter().find_map(|j| j.risk);
    let runs: Vec<String> = judged.iter().filter_map(|j| j.runs.clone()).collect();
    let code = judged.iter().any(|j| j.code);
    let never = judged.iter().find_map(|j| j.offer.as_ref().err().copied());
    let mut lines: Vec<String> = part.line.take().into_iter().collect();
    for r in &runs {
        lines.push(format!(
            "It runs “{r}”, with the code of the copy as it is then."
        ));
    }
    // About a file outside the copy or in `.git` the question itself says enough.
    let said = |s: &(Step, Place)| s.0.kind == StepKind::Edit && s.1 != Place::Inside;
    let quiet = steps.iter().any(said)
        || steps.iter().all(|(s, _)| s.kind == StepKind::Read)
        || setting == Setting::PlanFirst;
    if !quiet {
        match (risk, never) {
            (Some(risk), Some(_)) if setting == Setting::Automatic => {
                lines.push(format!("This one asks every time. {risk}"));
            }
            (Some(risk), None) if setting == Setting::Automatic => {
                lines.push(format!("Automatic asks about this. {risk}"));
            }
            (_, Some(never)) => lines.push(format!("This one asks every time. {never}")),
            _ => {}
        }
    }
    part.line = Some(there(&lines.join("\n"), works)).filter(|l| !l.is_empty());
    part.title = there(&part.title, works);
    if never.is_some() || setting == Setting::PlanFirst || q.kind != QuestionKind::Permission {
        return None;
    }
    let about = |(s, _): &(Step, Place)| {
        let mut line: Vec<String> = s.more.iter().filter(|m| !passing(m)).cloned().collect();
        line.extend(runs.iter().map(|r| format!("Runs “{r}”.")));
        Some(line.join(" ")).filter(|l| !l.is_empty())
    };
    let mut offers: Vec<(Offer, Option<String>)> = vec![];
    for (step, j) in steps.iter().zip(judged) {
        let offer = j.offer.ok()?;
        if !offers.iter().any(|(o, _)| *o == offer) {
            offers.push((offer, about(step)));
        }
    }
    let (here, all, what) = match offers.first()?.0.kind {
        Edits => (
            "Allow all edits in this task".to_string(),
            None,
            match works {
                WorksIn::Copy => {
                    "In its own copy. You still see each change in Review before a merge."
                }
                WorksIn::Folder => "In your own folder. Each change stands in the chat, with Undo.",
                WorksIn::Alone => "In the folder of this chat.",
            }
            .to_string(),
        ),
        Command => (
            "Always allow in this task".into(),
            project.map(|p| format!("Always allow in {p}")),
            match code {
                true => "Only exactly this command, also when the code it runs has changed.".into(),
                false => "Only exactly this command.".into(),
            },
        ),
        Site => (
            "Always allow this site in this task".into(),
            project.map(|p| format!("Always allow this site in {p}")),
            format!("Every page of {}.", offers.first()?.0.text),
        ),
        Search => (
            "Always allow searching in this task".into(),
            project.map(|p| format!("Always allow searching in {p}")),
            "Only searching. Opening a site still asks.".into(),
        ),
        Page => (
            "Allow using the page in this task".into(),
            project.map(|p| format!("Allow using the page in {p}")),
            "Opening, reading, clicking and typing. Only pages of this computer.".into(),
        ),
    };
    let answer = |id: &str, label: String, line: String| Answer {
        id: id.into(),
        label,
        line: Some(line),
        main: false,
        preview: None,
        picture: None,
    };
    if let Some(first) = part.answers.first_mut() {
        first.label = "Allow once".into();
    }
    let at = part.answers.len().min(1);
    if let Some(label) = all {
        let line = format!("{what} In its other tasks and new ones too.");
        part.answers
            .insert(at, answer("allow_project", label, line));
    }
    part.answers.insert(at, answer("allow_task", here, what));
    Some(offers)
}

/// Our words are about a copy. A task can also work in the user's own folder, or in the folder of a chat.
fn there(text: &str, works: WorksIn) -> String {
    let (own, here) = match works {
        WorksIn::Copy => return text.into(),
        WorksIn::Folder => (
            "the project's folder",
            "It's in your own folder. You can undo it afterwards.",
        ),
        WorksIn::Alone => (
            "the folder of this chat",
            "It's in the folder of this chat.",
        ),
    };
    let many = here
        .replacen("It's", "They're", 1)
        .replace("undo it", "undo them");
    text.replace(
        "It's in the task's own copy. Your folder stays as it is.",
        here,
    )
    .replace(
        "They're in the task's own copy. Your folder stays as it is.",
        &many,
    )
    .replace("the task's copy", own)
    .replace("the task’s copy", own)
    .replace(
        "so you wouldn’t see the change in Review",
        "so Undo can’t bring it back",
    )
    .replace("in this copy", "in this folder")
    .replace("The copy has", "The folder has")
    .replace("the copy", "the folder")
}

/// Tells every window what is in the list now.
pub fn show(e: &crate::engine::Engine) {
    let allowed = e.allowed.all();
    e.hub.change(Change::Allowed { allowed });
}

// ---------- the rules

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Rule {
    shown: AllowRule,
    covers: Offer,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    rules: Vec<Rule>,
    /// Questions in Full access wait for the user too.
    #[serde(default)]
    waits: bool,
    /// For Undo.
    #[serde(skip)]
    removed: Vec<Rule>,
}

pub struct Allowed {
    file: PathBuf,
    kept: Mutex<Kept>,
}

impl Allowed {
    /// A file that can't be read is no rules, and then everything asks.
    pub fn open(data: &Path) -> Self {
        let file = data.join("allowed.json");
        let kept = computer::load(&file);
        Self {
            file,
            kept: Mutex::new(kept.unwrap_or_default()),
        }
    }

    pub fn waits(&self) -> bool {
        lock(&self.kept).waits
    }

    pub fn wait_always(&self, waits: bool) -> Result<(), Problem> {
        self.change(|k| k.waits = waits)
    }

    pub fn all(&self) -> Vec<AllowRule> {
        let kept = lock(&self.kept);
        kept.rules.iter().map(|r| r.shown.clone()).collect()
    }

    /// Written whole and then renamed, so a cut-off write never leaves half a file. What isn't saved doesn't count.
    fn change<T>(&self, f: impl FnOnce(&mut Kept) -> T) -> Result<T, Problem> {
        let mut kept = lock(&self.kept);
        let (rules, removed, waits) = (kept.rules.clone(), kept.removed.clone(), kept.waits);
        let out = f(&mut kept);
        let saved = serde_json::to_vec_pretty(&*kept)
            .map_err(std::io::Error::from)
            .and_then(|text| computer::save(&self.file, &text));
        match saved {
            Ok(()) => Ok(out),
            Err(e) => {
                (kept.rules, kept.removed, kept.waits) = (rules, removed, waits);
                Err(crate::engine::disk(e))
            }
        }
    }

    /// The rule that lets this go: first one of the task itself.
    pub fn covers(&self, task: &Task, offer: &Offer) -> Option<(Id, bool)> {
        let kept = lock(&self.kept);
        let fits = |r: &&Rule| {
            r.covers == *offer
                && r.shown.project == task.project
                && r.shown.task.as_ref().is_none_or(|t| *t == task.id)
        };
        let fit: Vec<&Rule> = kept.rules.iter().filter(fits).collect();
        let best = fit
            .iter()
            .find(|r| r.shown.task.is_some())
            .or(fit.first())?;
        Some((best.shown.id.clone(), best.shown.task.is_some()))
    }

    /// When it was used last is only for the list, so a full disk is no reason to stop.
    pub fn used(&self, ids: &[Id]) {
        let _ = self.change(|kept| {
            for r in kept.rules.iter_mut().filter(|r| ids.contains(&r.shown.id)) {
                r.shown.used = Some(time::now());
                r.shown.uses += 1;
            }
        });
    }

    /// Gives the ids, for Undo of the answer. One for the same thing with other files behind it goes away.
    pub fn add(
        &self,
        task: &Task,
        whole_project: bool,
        offers: Vec<(Offer, Option<String>)>,
    ) -> Result<Vec<Id>, Problem> {
        let scope = (!whole_project).then(|| task.id.clone());
        self.change(|kept| {
            let mut ids = vec![];
            for (covers, line) in offers {
                let same = |r: &Rule| {
                    (&r.shown.project, &r.shown.task) == (&task.project, &scope)
                        && (r.covers.kind, &r.covers.text, &r.covers.more)
                            == (covers.kind, &covers.text, &covers.more)
                };
                kept.rules.retain(|r| !same(r));
                let shown = AllowRule {
                    id: time::new_id(),
                    project: task.project.clone(),
                    task: scope.clone(),
                    kind: covers.kind,
                    text: covers.text.clone(),
                    line,
                    made: time::now(),
                    used: None,
                    uses: 0,
                };
                ids.push(shown.id.clone());
                kept.rules.push(Rule { shown, covers });
            }
            ids
        })
    }

    /// It stops counting at once.
    pub fn remove(&self, id: &Id) -> Result<(), Problem> {
        self.change(|kept| {
            if let Some(i) = kept.rules.iter().position(|r| r.shown.id == *id) {
                let gone = kept.rules.remove(i);
                kept.removed.push(gone);
            }
        })
    }

    pub fn bring_back(&self, id: &Id) -> Result<(), Problem> {
        self.change(|kept| match kept.removed.iter().position(|r| r.shown.id == *id) {
            Some(i) => {
                let back = kept.removed.remove(i);
                let at = kept.rules.partition_point(|r| r.shown.made <= back.shown.made);
                kept.rules.insert(at, back);
                Ok(())
            }
            None => Err(problem(
                "This can't be brought back anymore. The agent asks again, and then you can allow it there.",
                None,
            )),
        })?
    }

    /// The task or the project is gone, or the answer that made these was taken back.
    pub fn forget(&self, gone: impl Fn(&AllowRule) -> bool) -> bool {
        let any = {
            let mut kept = lock(&self.kept);
            kept.removed.retain(|r| !gone(&r.shown));
            kept.rules.iter().any(|r| gone(&r.shown))
        };
        // Also when it can't be saved: these may not count anymore.
        if any
            && self
                .change(|kept| kept.rules.retain(|r| !gone(&r.shown)))
                .is_err()
        {
            lock(&self.kept).rules.retain(|r| !gone(&r.shown));
        }
        any
    }
}

#[cfg(test)]
mod tests;
