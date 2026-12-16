//! The user's own checks in the copy of a task, only on their click: see `task.checks.run`. They run the task's changed
//! code on this computer, so the commands come only from the list the user confirmed, kept in our data, never from the
//! project, the copy or an agent.

use super::*;
use agents::run::{self, Ended, Ran};
use tokio::sync::Notify;
use tokio::sync::mpsc::unbounded_channel;

/// The checks that run now.
pub struct Checker {
    rx: UnboundedReceiver<Heard>,
    stop: Arc<Notify>,
    run: JoinHandle<()>,
}

impl Drop for Checker {
    /// What runs ends with the worker: the job of the check closes, and Windows ends all of it.
    fn drop(&mut self) {
        self.run.abort();
    }
}

pub enum Heard {
    /// The values of `.env` files couldn't be read, so nothing ran.
    Refused(Problem),
    Started(u32, CheckKind, Step),
    Output(Id, String),
    Done(CheckKind, Step, Ran, u32),
}

/// What the checks say next. None: they're over. Never ends without checks.
pub async fn hear(c: &mut Option<Checker>) -> Option<Heard> {
    match c {
        Some(c) => c.rx.recv().await,
        None => std::future::pending().await,
    }
}

impl Worker {
    pub(super) fn run_checks(&mut self) -> Result<Reply, Problem> {
        if self.checker.is_some() {
            return Err(problem("The checks of this task already run.", None));
        }
        if self.getter.is_some() {
            return Err(problem(GETTING_READY, None));
        }
        if self.task.state == TaskState::Merging
            || self.task.merge.is_some()
            || self.merge.is_some()
            || self.checking
        {
            return Err(problem(
                "This task is being merged. Press Undo first, or wait until it's done.",
                None,
            ));
        }
        if self.turn || !self.sent.is_empty() || busy(self.task.state) {
            return Err(working());
        }
        let copy = PathBuf::from(&self.extra.copy);
        if self.extra.start.is_empty() || !copy.is_dir() {
            return Err(problem("This task has no files yet.", None));
        }
        let no_project = || problem("This chat has no project, so it has no checks.", None);
        let project = self.project()?.ok_or_else(no_project)?;
        let list = checks::saved(&self.e.data, &project.id)
            .ok_or_else(|| problem("Choose the checks of this project first.", None))?;
        if list.checks.is_empty() {
            return Err(problem(
                "This project has no checks yet. Add one first.",
                None,
            ));
        }
        let chat = self.task.chat.clone();
        let commands = list
            .checks
            .iter()
            .map(|c| self.e.store.hidden(&chat, &c.command))
            .collect();
        self.task.running_checks = Some(ChecksRun {
            commands,
            at: 0,
            began: time::now(),
        });
        let (tx, rx) = unbounded_channel();
        let stop = Arc::new(Notify::new());
        let (e, ends) = (self.e.clone(), stop.clone());
        let run = tokio::spawn(async move {
            // A check can print them, like an agent can.
            let (hider, chat) = (e.clone(), chat.clone());
            if let Err(p) = blocking(move || hide_env(&hider, &project, &chat)).await {
                let _ = tx.send(Heard::Refused(p));
                return;
            }
            let limit = Duration::from_secs(list.seconds.into());
            for (i, c) in list.checks.into_iter().enumerate() {
                let step = Step {
                    id: time::new_id(),
                    kind: StepKind::Command,
                    title: c.command.clone(),
                    why: None,
                    file: None,
                    diff: None,
                    more: vec![],
                };
                let _ = tx.send(Heard::Started(i as u32, c.kind, step.clone()));
                let (id, out) = (step.id.clone(), tx.clone());
                let heard = |t: &str| drop(out.send(Heard::Output(id.clone(), t.into())));
                let ran = run::check(&copy, &c.command, limit, &ends, heard).await;
                let stopped = ran.ended == Some(Ended::Stopped);
                let _ = tx.send(Heard::Done(c.kind, step, ran, list.seconds));
                if stopped {
                    break;
                }
            }
        });
        self.checker = Some(Checker { rx, stop, run });
        self.publish()?;
        Ok(Reply::Task {
            task: self.task.clone(),
        })
    }

    pub(super) fn stop_checks(&mut self) -> Result<Reply, Problem> {
        match &self.checker {
            Some(c) => {
                c.stop.notify_one();
                Ok(Reply::Done)
            }
            None => Err(problem("No checks run for this task.", None)),
        }
    }

    /// Ends them at once, with everything they started, also without a word in the chat.
    pub(super) fn drop_checks(&mut self) {
        if self.checker.take().is_some() {
            Trees::touched(&self.e, &self.task.id);
            self.task.running_checks = None;
        }
    }

    pub(super) fn checks_heard(&mut self, heard: Option<Heard>) {
        let chat = self.task.chat.clone();
        match heard {
            None => {
                self.checker = None;
                self.task.running_checks = None;
                let _ = self.publish();
            }
            Some(Heard::Refused(p)) => {
                self.add(None, Body::Note { text: p.text });
            }
            Some(Heard::Started(at, kind, step)) => {
                if let Some(r) = &mut self.task.running_checks {
                    r.at = at;
                }
                self.add(None, Body::CheckStarted { step, kind });
                let _ = self.publish();
            }
            Some(Heard::Output(id, add)) => self.live_output(id, &add),
            Some(Heard::Done(kind, step, ran, seconds)) => {
                Trees::touched(&self.e, &self.task.id);
                self.unsure.remove(&step.id);
                let ok = ran.ended.is_none() && ran.code == Some(0);
                let (ended, raw) = match ran.ended {
                    None => (None, None),
                    Some(Ended::Stopped) => (Some("You stopped it.".to_string()), None),
                    Some(Ended::TooLong) => (
                        Some(format!(
                            "Savrion ended it after {}, the time limit of this project's checks.",
                            took(seconds)
                        )),
                        None,
                    ),
                    Some(Ended::NotStarted(raw)) => (Some("It couldn't start.".into()), Some(raw)),
                };
                let text = raw.unwrap_or(ran.output);
                let (output, full) = self.kept(&step, text);
                let command = self.e.store.hidden(&chat, &step.title);
                self.task.checks.retain(|c| c.kind != kind);
                self.task.checks.push(Check {
                    kind,
                    command,
                    step: step.id.clone(),
                    ok,
                    code: ran.code,
                    at: time::now(),
                    ms: ran.ms,
                    edited_after: false,
                    by: CheckBy::User,
                });
                self.task.checks.sort_by_key(|c| c.kind as u8);
                self.add(
                    None,
                    Body::CheckDone {
                        step,
                        kind,
                        ok,
                        ms: ran.ms,
                        output,
                        full,
                        code: ran.code,
                        ended,
                    },
                );
                let _ = self.publish();
            }
        }
    }

    /// Shows what a command writes while it runs, without the secrets that are known.
    pub(super) fn live_output(&mut self, id: Id, add: &str) {
        let chat = self.task.chat.clone();
        let text = self.unsure.entry(id.clone()).or_default();
        text.push_str(add);
        let add = self.e.store.hidden_live(&chat, text);
        if !add.is_empty() {
            self.e.hub.change(Change::Delta {
                task: self.task.id.clone(),
                chat,
                id,
                kind: DeltaKind::Output,
                add,
            });
        }
    }

    /// The part worth showing in the chat, and the name of the whole output when it's long.
    pub(super) fn kept(&self, step: &Step, text: String) -> (Option<String>, Option<String>) {
        if text.trim().is_empty() {
            return (None, None);
        }
        if text.chars().count() <= OUTPUT {
            return (Some(text), None);
        }
        let chat = &self.task.chat;
        let saved = self.e.store.put_output(chat, &text).and_then(|full| {
            Ok((
                worth_showing(step.kind, &self.e.store.output(chat, &full)?),
                full,
            ))
        });
        match saved {
            Ok((output, full)) => (Some(output), Some(full)),
            Err(_) => (Some("Savrion couldn't save this output.".into()), None),
        }
    }
}

fn took(seconds: u32) -> String {
    match seconds {
        1 => "1 second".into(),
        s if s < 60 || s % 60 != 0 => format!("{s} seconds"),
        60 => "1 minute".into(),
        s => format!("{} minutes", s / 60),
    }
}

/// The values of the project's `.env` files, and of the user's other files that came to the copy, are taken out of
/// everything the chat saves and shows.
pub fn hide_env(e: &Engine, project: &Project, chat: &Id) -> Result<(), Problem> {
    let tasks = e.hub.tasks_of(&project.id).into_iter();
    let setup = tasks.filter(|t| t.chat == *chat).find_map(|t| t.setup);
    hide_files(e, project, chat, &setup.map_or(vec![], |s| s.list.files))
}

/// Also the values of these files of the user's folder.
pub fn hide_files(
    e: &Engine,
    project: &Project,
    chat: &Id,
    files: &[String],
) -> Result<(), Problem> {
    let mut all = String::new();
    let mut names = e.git.env_files(project)?;
    names.extend(
        files
            .iter()
            .filter(|f| !names.contains(f))
            .cloned()
            .collect::<Vec<_>>(),
    );
    for f in names {
        let text = env_text(&Path::new(&project.folder).join(&f))?;
        all += &crate::setup::values_of(&f, &text);
        all.push('\n');
    }
    e.store.hide(chat, &all).map_err(disk)
}
