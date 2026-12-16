//! What we know of the agents on this computer. An agent that is installed but doesn't answer, because its first start is
//! slow or a virus scanner has it, is asked again by itself. What it told before counts until then.

use crate::engine::Engine;
use protocol::AgentInfo;
use std::sync::Arc;
use std::time::Duration;

/// `new` as a check found it, with what a question that failed didn't tell from `old`.
pub fn settle(new: &mut AgentInfo, old: &AgentInfo) {
    if !new.found {
        return;
    }
    if new.version.is_none() {
        new.version = old.version.clone();
    }
    new.signed_in = new.signed_in.or(old.signed_in);
    if new.models.is_empty() {
        new.models = old.models.clone();
    }
}

/// It's there, but something it should have said is missing.
fn silent(a: &AgentInfo) -> bool {
    // One that speaks ACP says itself what is wrong, and its start can be slow. The user asks it again.
    a.acp.is_none()
        && a.found
        && (a.version.is_none() || a.signed_in == Some(true) && a.models.is_empty())
}

const FIRST: Duration = Duration::from_secs(5);
const MOST: Duration = Duration::from_secs(300);

pub async fn run(e: Arc<Engine>) {
    e.check_agents().await;
    let mut pause = FIRST;
    loop {
        tokio::time::sleep(pause).await;
        // Nobody looks: then it can wait until somebody does.
        if !e.hub.agents().iter().any(silent) || !e.hub.watched() {
            pause = FIRST;
            continue;
        }
        e.check_agents().await;
        pause = (pause * 2).min(MOST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{AgentKind, Model};

    fn info(version: Option<&str>, signed_in: Option<bool>, models: &[&str]) -> AgentInfo {
        let model = |m: &&str| Model {
            id: m.to_string(),
            name: m.to_string(),
            efforts: vec![],
            default: false,
        };
        AgentInfo {
            kind: AgentKind::Codex,
            version: version.map(Into::into),
            found: true,
            signed_in,
            models: models.iter().map(model).collect(),
            limits: vec![],
            estimates: vec![],
            key: None,
            old: None,
            acp: None,
            accounts: vec![],
            usual: None,
            counts: vec![],
        }
    }

    #[test]
    fn a_check_that_failed_forgets_nothing() {
        let old = info(Some("1.0"), Some(true), &["a", "b"]);
        let mut new = info(None, None, &[]);
        assert!(silent(&new));
        settle(&mut new, &old);
        assert_eq!(new, old);
        assert!(!silent(&new));

        // Only the list failed.
        let mut new = info(Some("1.1"), Some(true), &[]);
        assert!(silent(&new));
        settle(&mut new, &old);
        assert_eq!(new, info(Some("1.1"), Some(true), &["a", "b"]));

        // What it does say counts, also when that is worse.
        let mut new = info(Some("1.1"), Some(false), &["c"]);
        settle(&mut new, &old);
        assert_eq!(new, info(Some("1.1"), Some(false), &["c"]));

        // And when it's really gone, it's gone.
        let mut new = AgentInfo {
            found: false,
            ..info(None, None, &[])
        };
        settle(&mut new, &old);
        assert_eq!((new.version, new.models.len()), (None, 0));
    }
}
