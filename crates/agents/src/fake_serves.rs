//! `serve: <command> || <answer>` really runs that command in PowerShell, so that the engine has a program that goes on.

use super::*;
use crate::job::{Job, command};
use std::process::Stdio;

#[derive(Default)]
pub struct Serves {
    job: Option<Arc<Job>>,
    seen: crate::kept::Seen,
}

impl Serves {
    pub fn hear(&self, body: &Body) {
        self.seen.hear(body);
    }

    /// The end of a turn, as with a real agent. `keeps`: it wasn't Stop.
    pub fn over(&mut self, keeps: bool) -> Vec<Arc<Kept>> {
        let Some(job) = &self.job else { return vec![] };
        let programs = if keeps {
            self.seen.go_on(job, &[])
        } else {
            vec![]
        };
        job.end();
        programs
    }
}

impl Fake {
    pub(super) async fn serve(&mut self, text: &str) -> Result<(), Halt> {
        let (line, answer) = text.split_once("||").unwrap_or((text, "It runs."));
        let line = line.trim();
        let step = Recorded {
            kind: StepKind::Command,
            title: line.into(),
            why: None,
            file: None,
            ms: 0,
            ok: true,
            code: None,
            output: None,
            old: None,
            new: None,
            also: vec![],
            powershell: true,
        };
        if !self.step(step).await? {
            return self.say(LEFT_OUT).await;
        }
        let mut c = command("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", line])
            .current_dir(&self.how.cwd);
        c.envs(self.how.env.iter().map(|(k, v)| (k, v)));
        let child = c
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child
            && let Ok(job) = Job::new(&child)
        {
            let job = job.runs_for(&self.how.cwd);
            self.serves.job = Some(Arc::new(job));
            // Until the address in its answer is there, or the command is over.
            let ports = crate::addresses(answer);
            let until = Instant::now() + Duration::from_secs(20);
            while child.try_wait().is_ok_and(|e| e.is_none()) && Instant::now() < until {
                if ports.iter().any(|p| crate::listens(*p)) {
                    break;
                }
                let moment = tokio::time::Instant::now() + Duration::from_millis(50);
                if let Some(got) = self.heard(Some(moment)).await {
                    self.take(got)?;
                }
            }
            tokio::spawn(async move { child.wait().await });
        }
        self.say(answer.trim()).await
    }
}
