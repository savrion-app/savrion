//! In Full access and Automatic nobody looks at what a command deletes, and nothing waits for an answer either. So just
//! before such a command runs, what nobody could bring back is moved aside, and the command finds only the rest. What can't
//! be moved isn't deleted: the agent hears that and goes on without it. The same when a command doesn't say which files it
//! deletes: the agent writes that one out and goes on. The user isn't asked anything.

use super::*;
use crate::commands::found;
use crate::commands::gone::Gone;
use crate::ground::Ground;
use protocol::{LeftAlone, StepKind};
use std::sync::Mutex;
use std::time::SystemTime;

/// Names in a message to the agent.
const NAMES: usize = 20;

/// What the chat still has to say about it.
pub type Said = Arc<Mutex<Vec<Body>>>;

pub struct Rescue {
    e: Arc<Engine>,
    ground: Ground,
    task: Id,
    top: PathBuf,
    steps: Vec<(Id, Gone)>,
    /// When this turn began.
    since: SystemTime,
    said: Said,
}

/// What the steps delete, as far as the disk tells now.
#[derive(Default)]
struct Look {
    /// Per step.
    paths: Vec<Vec<String>>,
    /// Why the command can't run as it is.
    held: Vec<String>,
}

impl Worker {
    /// None: these steps clearly delete nothing. Most of them don't.
    pub(super) fn rescue(&self, steps: &[(Step, Place)], said: &Said) -> Option<Rescue> {
        // The same name here is another file, and nothing here may move for it.
        if self.task.spot.is_some() {
            return None;
        }
        let agent = self.e.plays(self.task.agent);
        let top = PathBuf::from(&self.extra.copy);
        let steps: Vec<(Id, Gone)> = steps
            .iter()
            .filter(|(s, _)| s.kind == StepKind::Command)
            .map(|(s, _)| (s.id.clone(), crate::allow::deletes(&top, agent, s)))
            .filter(|(_, g)| !g.nothing())
            .collect();
        (!steps.is_empty()).then(|| Rescue {
            e: self.e.clone(),
            ground: self.ground(),
            task: self.task.id.clone(),
            top,
            steps,
            since: SystemTime::now() - self.began.elapsed(),
            said: said.clone(),
        })
    }

    /// What was moved away, in the chat. It comes before the step itself.
    pub(super) fn say_rescued(&mut self, said: &Said) {
        for body in std::mem::take(&mut *lock(said)) {
            if !self.add(None, body) {
                return;
            }
        }
    }
}

impl Rescue {
    /// Takes a moment: it looks what is in the folders. Gives `yes`, or what the agent hears instead.
    pub fn run(self, yes: In) -> In {
        let In::Allow { ask } = yes else { return yes };
        let look = match self.look() {
            Ok(look) => look,
            // Without an answer we don't know what would be lost, so it stays.
            Err(p) => {
                return In::Deny {
                    ask,
                    why: format!(
                        "Savrion didn't run this command. It couldn't see what it would delete: {} Try it again, or go on \
                         without it.",
                        p.text
                    ),
                };
            }
        };
        // Before anything moves: the rest of the command doesn't run either.
        if !look.held.is_empty() {
            return In::Deny {
                ask,
                why: rewrite(look.held),
            };
        }
        let (mut all, mut moved) = (vec![], vec![]);
        for ((step, _), paths) in self.steps.iter().zip(&look.paths) {
            let (went, left, bytes) = match self.ground.rescue(&self.e, &self.task, paths) {
                Ok(r) => (r.went, r.left, r.bytes),
                Err(p) => {
                    let left = paths.iter().map(|path| LeftAlone {
                        path: path.clone(),
                        why: p.text.clone(),
                    });
                    (vec![], left.collect(), 0)
                }
            };
            if went.is_empty() && left.is_empty() {
                continue;
            }
            all.extend(left.clone());
            moved.extend(went.clone());
            lock(&self.said).push(Body::StepRescued {
                step: step.clone(),
                went,
                left,
                bytes,
            });
        }
        match all.is_empty() {
            true => In::Allow { ask },
            false => In::Deny {
                ask,
                why: why(&all, &moved),
            },
        }
    }

    fn look(&self) -> Result<Look, Problem> {
        let mut look = Look::default();
        for (_, gone) in &self.steps {
            let (mut now, mut later) = (vec![], vec![]);
            for d in &gone.paths {
                if found::unclear(&self.top, d) {
                    let name = d.path.trim_end_matches('/');
                    look.held.push(format!(
                        "{}: this is a link to another folder. Delete {name} for the link itself, or {name}/* for what is in \
                         the folder.",
                        d.path
                    ));
                }
                let names = found::deleted(&self.top, d);
                if d.waits { &mut later } else { &mut now }.extend(names);
            }
            for f in &gone.finds {
                let names = found::find(&self.top, f);
                if f.waits { &mut later } else { &mut now }.extend(names);
            }
            for c in &gone.cleans {
                let at = self.top.join(&c.folder);
                let names = self.e.git.would_clean(&at, &c.args)?;
                let names = names.iter().map(|n| at.join(n));
                if c.waits { &mut later } else { &mut now }.extend(names);
            }
            for u in &gone.unread {
                let held = match &u.under {
                    Some(folder) => {
                        let names = git::matching(&self.top, folder, true);
                        // The history of Git never has a copy. A command that is about it says so.
                        let git = u.text.contains(".git");
                        let lost = self.lost(names)?;
                        lost.iter().any(|n| git || !n.ends_with("/.git"))
                    }
                    None => true,
                };
                if held {
                    look.held
                        .push(format!("{}: it doesn't say which files these are.", u.text));
                }
            }
            for name in self.lost(later)? {
                look.held.push(format!(
                    "{name}: something before it in the same command still needs it, or decides whether it goes."
                ));
            }
            look.paths.push(self.names(now));
        }
        Ok(look)
    }

    /// Which of these nobody could bring back.
    fn lost(&self, paths: Vec<PathBuf>) -> Result<Vec<String>, Problem> {
        let paths = self.names(paths);
        match paths.is_empty() {
            true => Ok(vec![]),
            false => self.ground.would_rescue(&self.e, &self.task, &paths),
        }
    }

    /// Without what the agent made itself for a moment: that just goes.
    fn names(&self, paths: Vec<PathBuf>) -> Vec<String> {
        let real = |p: &Path| p.canonicalize().ok();
        let (temp, top) = (real(&std::env::temp_dir()), real(&self.top));
        let passes = |p: &PathBuf| {
            let place = p.parent().and_then(real);
            let new = || {
                let made = std::fs::symlink_metadata(p).and_then(|m| m.created());
                made.is_ok_and(|t| t >= self.since)
            };
            let within = |of: &Option<PathBuf>| {
                place
                    .as_ref()
                    .zip(of.as_ref())
                    .is_some_and(|(p, of)| p.starts_with(of))
            };
            within(&temp) && !within(&top) && new()
        };
        let stays = paths.into_iter().filter(|p| !passes(p));
        stays.map(|p| p.to_string_lossy().into_owned()).collect()
    }
}

/// For the agent, when a command can't run before it's written in another way.
fn rewrite(mut held: Vec<String>) -> String {
    held.dedup();
    let more = held.len().saturating_sub(NAMES);
    held.truncate(NAMES);
    let mut list: String = held.iter().map(|h| format!("- {h}\n")).collect();
    if more > 0 {
        list += &format!("- and {more} more\n");
    }
    format!(
        "Savrion didn't run this command, so nothing happened yet. It deletes something that maybe nobody can bring back, and \
         Savrion first has to see which files that are:\n{list}Do this yourself, without asking the user: run the rest \
         first, and then write this delete as its own command with the full names of the files, without variables. Such as: \
         rm -rf \"old/film one.mov\" \"old/b.mov\", or in PowerShell: Remove-Item -LiteralPath \"old/film one.mov\", \
         \"old/b.mov\" -Recurse -Force. Look the names up first when you don't know them. Then go on with your \
         work. When nothing in the command deletes a file, write it in a simpler way."
    )
}

fn why(left: &[LeftAlone], moved: &[String]) -> String {
    let list = |names: Vec<String>| {
        let more = names.len().saturating_sub(NAMES);
        let mut names: Vec<String> = names
            .into_iter()
            .take(NAMES)
            .map(|n| format!("- {n}"))
            .collect();
        if more > 0 {
            names.push(format!("- and {more} more"));
        }
        names.join("\n")
    };
    let stays = list(
        left.iter()
            .map(|l| format!("{}: {}", l.path, l.why))
            .collect(),
    );
    let gone = match moved {
        [] => String::new(),
        _ => format!(
            "\nThese are gone already, so they count as deleted:\n{}",
            list(moved.to_vec())
        ),
    };
    format!(
        "Savrion didn't run this command. It would delete something that nobody could bring back, and that couldn't be moved \
         to a safe place first:\n{stays}{gone}\nLeave the first where it is and don't try to delete it in another way. Run the \
         rest of the command without it and go on with your work. The user sees it under \"Left for you\"."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_hears_what_stays_and_that_it_goes_on() {
        let one = |n: usize| LeftAlone {
            path: format!("film {n}.mov"),
            why: "It's open in another program.".into(),
        };
        let says = why(&(1..=25).map(one).collect::<Vec<_>>(), &[]);
        assert!(
            says.contains("- film 1.mov: It's open in another program.\n"),
            "{says}"
        );
        assert!(
            says.contains("- and 5 more\n") && !says.contains("film 21"),
            "{says}"
        );
        assert!(
            says.contains("go on with your work") && !says.contains("gone already"),
            "{says}"
        );
        let says = why(&[one(1)], &["old.mov".into()]);
        assert!(says.contains("count as deleted:\n- old.mov\n"), "{says}");
    }

    #[test]
    fn the_agent_hears_how_to_write_a_delete() {
        let says = rewrite((1..=25).map(|n| format!("$X/{n}: which.")).collect());
        assert!(says.contains("\n- $X/1: which.\n"), "{says}");
        assert!(
            says.contains("- and 5 more\n") && !says.contains("$X/21"),
            "{says}"
        );
        assert!(
            says.contains("as its own command with the full names"),
            "{says}"
        );
        assert!(says.contains("without asking the user"), "{says}");
    }
}
