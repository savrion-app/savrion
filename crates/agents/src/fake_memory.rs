//! What the test agent knows of a chat: every message it got, also after it was started again. So a test can ask
//! "what do you know?" and see what a chat that went back really forgot.
//!
//! It's kept as long as the engine runs, and in the folder `SAVRION_FAKE_MEMORY` also after that.

use super::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

static ALL: LazyLock<Mutex<HashMap<String, Vec<String>>>> = LazyLock::new(Mutex::default);

/// With `SAVRION_FAKE_WRITER`, a folder: this agent is the only one that writes in its chat, and it doesn't begin when there is
/// another one. The pretend program in a terminal has the same lock.
pub fn writer(how: &Start, session: &str) -> Result<Option<std::fs::File>, Problem> {
    let Some(dir) = setting(how, "SAVRION_FAKE_WRITER").filter(|_| !how.aside) else {
        return Ok(None);
    };
    let two = |e: String| Problem {
        kind: ProblemKind::Other,
        text: "This chat already has an active writer.".into(),
        detail: Some(e),
    };
    let file = PathBuf::from(dir).join(format!("writer-{session}"));
    let new = std::fs::File::create(file).map_err(|e| two(e.to_string()))?;
    new.try_lock().map_err(|e| two(e.to_string()))?;
    Ok(Some(new))
}

#[derive(Default)]
pub struct Memory {
    session: String,
    file: Option<PathBuf>,
    /// None: this chat goes on from before and nothing is known of it.
    heard: Option<Vec<String>>,
    /// Nobody can go on with this chat later.
    aside: bool,
}

impl Memory {
    /// False: the place that it should go back to isn't there.
    pub fn open(&mut self, how: &Start, resumed: Option<String>, session: &str) -> bool {
        let dir = setting(how, "SAVRION_FAKE_MEMORY").map(PathBuf::from);
        let file = |name: &str| dir.as_ref().map(|d| d.join(format!("{name}.json")));
        (self.session, self.file, self.aside) = (session.into(), file(session), how.aside);
        self.heard = match resumed {
            None => Some(vec![]),
            Some(old) => {
                let saved = || serde_json::from_slice(&std::fs::read(file(&old)?).ok()?).ok();
                let known = ALL
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&old)
                    .cloned();
                known.or_else(saved)
            }
        };
        if let Some(at) = &how.at {
            let n = at
                .parse()
                .ok()
                .filter(|n| self.heard.as_ref().is_some_and(|h| *n <= h.len()));
            let Some(n) = n else { return false };
            self.heard.iter_mut().for_each(|h| h.truncate(n));
        }
        self.keep();
        true
    }

    pub fn hear(&mut self, text: &str) {
        self.heard.iter_mut().for_each(|h| h.push(text.into()));
        self.keep();
    }

    pub fn place(&self) -> Option<String> {
        self.heard
            .as_ref()
            .map(|h| h.len().to_string())
            .filter(|n| n != "0")
    }

    pub fn words(&self) -> String {
        match self.heard.as_deref() {
            None => "I don't know what was said before.".into(),
            Some(all) => format!("I know: {}", all.join(" | ")),
        }
    }

    fn keep(&self) {
        let Some(heard) = self.heard.as_ref().filter(|_| !self.aside) else {
            return;
        };
        let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        all.insert(self.session.clone(), heard.clone());
        if let Some(file) = &self.file {
            let _ = std::fs::create_dir_all(file.parent().unwrap_or(file));
            let _ = std::fs::write(file, serde_json::to_vec(heard).unwrap_or_default());
        }
    }
}

/// What it still knows of a chat after the engine ended.
pub(crate) fn told(session: &str) -> Option<Vec<String>> {
    let dir = PathBuf::from(std::env::var_os("SAVRION_FAKE_MEMORY")?);
    serde_json::from_slice(&std::fs::read(dir.join(format!("{session}.json"))).ok()?).ok()
}

impl Fake {
    pub(super) fn tell_place(&self) {
        if let Some(at) = self.memory.place() {
            self.send(Out::Point { at, whole: true });
        }
    }
}
