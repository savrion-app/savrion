//! What we know of the agents on this computer. An agent that is installed but doesn't answer, because its first start is
//! slow or a virus scanner has it, is asked again by itself. What it told before counts until then.

use crate::engine::Engine;
use protocol::{AgentInfo, Limit};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;

/// `new` as a check found it, with what a question that failed didn't tell from `old`.
pub fn settle(new: &mut AgentInfo, old: &AgentInfo) {
    // An explicit failure or a disabled agent must not look ready from an earlier check.
    if !new.found
        || new
            .acp
            .as_ref()
            .is_some_and(|a| !a.on || a.trouble.is_some())
    {
        return;
    }
    if new.version.is_none() {
        new.version = old.version.clone();
    }
    // A custom agent requests sign-in by rejecting session/new. After it accepts a
    // new session, we no longer have that request or proof of a provider login.
    if !matches!(new.kind, protocol::AgentKind::Acp(_)) {
        new.signed_in = new.signed_in.or(old.signed_in);
    }
    if new.models.iter().all(|m| crate::connect::through(&m.id)) {
        new.models = old.models.clone();
    }
    // Without its limits it didn't say its saved resets either.
    if new.limits.is_empty() && new.resets.is_none() && new.signed_in != Some(false) {
        new.resets = old.resets.clone();
    }
}

/// Each report can describe just one plan window. Keep other unexpired windows,
/// and prefer a reading that changed during a slow check. A reset can lower it.
fn merge_limits(new: &mut Vec<Limit>, live: &[Limit], before: Option<&[Limit]>) {
    let millis = crate::time::millis;
    let now = millis(&crate::time::now());
    for current in live {
        let resets = current.resets.as_deref().and_then(millis);
        if resets.is_some() && resets <= now {
            continue;
        }
        match new.iter_mut().find(|l| l.name == current.name) {
            None => new.push(current.clone()),
            Some(row) if before.is_some_and(|old| !old.contains(current)) => {
                row.clone_from(current);
            }
            _ => {}
        }
    }
}

pub fn report(live: &mut Vec<Limit>, limits: &[Limit]) {
    let mut new = limits.to_vec();
    merge_limits(&mut new, live, None);
    *live = new;
}

/// Match by agent and account, never by position.
pub fn reconcile_limits(checked: &mut AgentInfo, before: &[AgentInfo], live: &[AgentInfo]) {
    let old = before.iter().find(|a| a.kind == checked.kind);
    let now = live.iter().find(|a| a.kind == checked.kind);
    let unavailable = !checked.found
        || checked
            .acp
            .as_ref()
            .is_some_and(|a| !a.on || a.trouble.is_some());
    if unavailable || checked.signed_in == Some(false) {
        checked.limits.clear();
        checked.resets = None;
    } else if let Some(now) = now {
        // One was used during the check, or looked at since.
        if old.is_some_and(|a| a.resets != now.resets) {
            checked.resets = now.resets.clone();
        }
        let prior = old.map_or(&[][..], |a| a.limits.as_slice());
        merge_limits(&mut checked.limits, &now.limits, Some(prior));
    }
    for account in &mut checked.accounts {
        let same = |a: &&protocol::Account| a.id == account.id;
        if unavailable || account.signed_in == Some(false) {
            account.limits.clear();
            account.resets = None;
        } else if let Some(current) = now.and_then(|a| a.accounts.iter().find(same)) {
            let old = old.and_then(|a| a.accounts.iter().find(same));
            if old.is_some_and(|a| a.resets != current.resets) {
                account.resets = current.resets.clone();
            }
            let prior = old.map_or(&[][..], |a| a.limits.as_slice());
            merge_limits(&mut account.limits, &current.limits, Some(prior));
        }
    }
}

/// `unsure`: the shell of the user hasn't said yet where programs are. Then an agent that isn't found is left out for now,
/// so the window looks on instead of saying that it isn't installed.
pub fn sure(mut checked: Vec<AgentInfo>, unsure: bool) -> Vec<AgentInfo> {
    checked.retain(|a| a.found || !unsure);
    checked
}

/// It's there, but something it should have said is missing.
fn silent(a: &AgentInfo) -> bool {
    // One that speaks ACP says itself what is wrong, and its start can be slow. The user asks it again.
    a.acp.is_none()
        && a.found
        && (a.version.is_none()
            || a.signed_in == Some(true) && a.models.iter().all(|m| crate::connect::through(&m.id)))
}

const SOON: Duration = Duration::from_millis(200);
const FIRST: Duration = Duration::from_secs(5);
const MOST: Duration = Duration::from_secs(300);

pub async fn run(e: Arc<Engine>) {
    let mut turn = computer::turn();
    // On a Mac and Linux the shell of the user says first where programs are, and its settings can be heavy.
    if cfg!(unix) {
        e.first_picture().await;
    }
    e.check_agents().await;
    let mut left = e.left_out.subscribe();
    let mut pause = FIRST;
    loop {
        // An agent was left out of the last check, also of one that somebody asked for. What the shell says at last counts
        // at once, also when that is nothing.
        if *left.borrow() {
            tokio::time::sleep(SOON).await;
        } else {
            let _ = timeout(pause, left.wait_for(|l| *l)).await;
        }
        let left_out = *left.borrow();
        // The shell of the user said only now where programs are, or was given up, or its settings changed.
        if turn != computer::turn() || left_out && !computer::unsure() {
            turn = computer::turn();
            e.check_agents().await;
            continue;
        }
        if left_out {
            continue;
        }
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
            subagent_models: vec![],
            limits: vec![],
            resets: None,
            estimates: vec![],
            key: None,
            old: None,
            acp: None,
            accounts: vec![],
            usual: None,
            counts: vec![],
        }
    }

    fn account(id: &str, used: f32) -> protocol::Account {
        protocol::Account {
            id: id.into(),
            name: id.into(),
            folder: id.into(),
            ours: true,
            signed_in: Some(true),
            models: vec![],
            limits: quota(used),
            resets: None,
            same: false,
            has: Default::default(),
            projects: vec![],
        }
    }

    fn quota(used: f32) -> Vec<protocol::Limit> {
        vec![protocol::Limit {
            name: "5 hours".into(),
            used,
            resets: None,
        }]
    }

    #[test]
    fn nobody_hears_that_an_agent_is_missing_before_the_shell_answered() {
        let there = info(Some("1"), Some(true), &["one"]);
        let mut missing = info(None, None, &[]);
        (missing.kind, missing.found) = (AgentKind::Claude, false);
        let all = vec![missing.clone(), there.clone()];
        assert_eq!(sure(all.clone(), true), vec![there]);
        assert_eq!(sure(vec![missing], true), vec![]);
        assert_eq!(sure(all.clone(), false), all);
    }

    #[test]
    fn live_limit_refresh_keeps_distinct_meters() {
        let hub = crate::hub::Hub::default();
        let mut a = info(Some("1"), Some(true), &["one"]);
        a.limits = quota(80.0);
        let before = vec![a];
        let mut live = before.clone();
        live[0].limits = quota(85.0);
        hub.change(protocol::Change::Agents { agents: live });
        let mut checked = before.clone();
        let week = protocol::Limit {
            name: "Week".into(),
            used: 12.0,
            resets: None,
        };
        checked[0].limits = vec![week.clone()];
        hub.checked_agents(&before, &mut checked);
        assert!(checked[0].limits.contains(&week));
        assert!(checked[0].limits.contains(&quota(85.0)[0]));
    }

    #[tokio::test]
    async fn live_limit_partial_report_keeps_the_other_meter_on_its_account() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::open(dir.path(), true).unwrap();
        let mut a = info(Some("1"), Some(true), &["one"]);
        a.accounts = vec![account("work", 80.0), account("other", 40.0)];
        e.hub.change(protocol::Change::Agents { agents: vec![a] });
        let week = protocol::Limit {
            name: "Week".into(),
            used: 12.0,
            resets: None,
        };
        let work = "work".to_string();
        e.accounts
            .heard(&e, AgentKind::Codex, &work, std::slice::from_ref(&week));
        let saved = e.limits(AgentKind::Codex, &work);
        assert!(saved.contains(&quota(80.0)[0]));
        assert!(saved.contains(&week));
        assert_eq!(e.limits(AgentKind::Codex, &"other".into()), quota(40.0));
        assert!(e.limits(AgentKind::Codex, &String::new()).is_empty());
    }

    #[tokio::test]
    async fn live_limit_parallel_reports_preserve_the_cap_and_a_real_reset() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::open(dir.path(), true).unwrap();
        let mut a = info(Some("1"), Some(true), &["one"]);
        a.limits = quota(80.0);
        a.accounts.push(account("work", 10.0));
        e.hub.change(protocol::Change::Agents { agents: vec![a] });
        let agent = AgentKind::Codex;
        let task: protocol::Task = serde_json::from_value(serde_json::json!({
            "id": "t", "project": "p", "chat": "c", "title": "test", "agent": "codex",
            "setting": "ask_me", "state": "failed", "since": "", "created": "", "seq": 0,
            "lines": {"files":0, "added":0, "removed":0}, "queue": [], "works": "copy"
        }))
        .unwrap();
        e.caps
            .set(
                &e,
                protocol::Cap {
                    id: String::new(),
                    agent: Some(agent),
                    unit: protocol::CapUnit::Percent,
                    per: protocol::CapPer::Day,
                    limit: Some("5 hours".into()),
                    amount: 75.0,
                    used: None,
                    more: 0.0,
                },
            )
            .unwrap();
        assert!(e.caps.reached(&e, &task).is_some());
        let usual = String::new();
        let work = "work".to_string();
        let week = protocol::Limit {
            name: "Week".into(),
            used: 12.0,
            resets: None,
        };
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                start.wait();
                e.accounts.heard(&e, agent, &work, &quota(35.0));
            });
            start.wait();
            e.accounts
                .heard(&e, agent, &usual, std::slice::from_ref(&week));
        });
        assert_eq!(e.limits(agent, &work), quota(35.0));
        assert!(e.limits(agent, &usual).contains(&week));
        assert!(e.caps.reached(&e, &task).is_some());
        e.accounts.heard(&e, agent, &usual, &quota(0.0));
        assert!(e.caps.reached(&e, &task).is_none());
    }

    #[test]
    fn live_limit_refresh_keeps_a_missing_meter_until_reset() {
        let hub = crate::hub::Hub::default();
        let mut a = info(Some("1"), Some(true), &["one"]);
        a.limits = quota(80.0);
        a.limits.push(protocol::Limit {
            name: "Old".into(),
            used: 95.0,
            resets: Some(crate::time::ago(60_000)),
        });
        let before = vec![a];
        hub.change(protocol::Change::Agents {
            agents: before.clone(),
        });
        let mut checked = before.clone();
        checked[0].limits = vec![protocol::Limit {
            name: "Week".into(),
            used: 12.0,
            resets: None,
        }];
        hub.checked_agents(&before, &mut checked);
        assert!(checked[0].limits.contains(&quota(80.0)[0]));
        assert!(!checked[0].limits.iter().any(|l| l.name == "Old"));
    }

    #[tokio::test]
    async fn live_limit_late_report_cannot_sign_an_account_back_in() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::open(dir.path(), true).unwrap();
        let mut a = info(Some("1"), Some(true), &["one"]);
        let mut work = account("work", 30.0);
        work.signed_in = Some(false);
        work.limits.clear();
        a.accounts.push(work.clone());
        e.hub.change(protocol::Change::Agents { agents: vec![a] });
        e.accounts
            .heard(&e, AgentKind::Codex, &work.id, &quota(95.0));
        assert_eq!(e.hub.agents()[0].accounts, vec![work]);
    }

    #[test]
    fn quota_refresh_keeps_new_readings_for_the_right_account() {
        let hub = crate::hub::Hub::default();
        let mut a = info(Some("1"), Some(true), &["one"]);
        a.limits = quota(20.0);
        a.accounts = vec![account("work", 30.0), account("other", 40.0)];
        let mut b = a.clone();
        b.kind = AgentKind::Claude;
        hub.change(protocol::Change::Agents { agents: vec![a, b] });
        // The slow check has started. Two turn reports arrive before it finishes.
        let before = hub.agents();
        let mut live = before.clone();
        live[0].limits = quota(50.0);
        live[0].accounts[0].limits = quota(10.0);
        hub.change(protocol::Change::Agents { agents: live });

        let mut checked = before.clone();
        checked[0].version = Some("2".into());
        checked[0].limits.clear();
        checked[0].accounts = vec![account("other", 45.0), account("work", 32.0)];
        checked[1].accounts[0].limits = quota(65.0);
        hub.checked_agents(&before, &mut checked);
        assert_eq!(hub.agents(), checked);
        assert_eq!(checked[0].version.as_deref(), Some("2"));
        assert_eq!(checked[0].limits, quota(50.0));
        assert_eq!(checked[0].accounts[0].limits, quota(45.0));
        assert_eq!(checked[0].accounts[1].limits, quota(10.0));
        assert_eq!(checked[1].accounts[0].limits, quota(65.0));
    }

    #[test]
    fn quota_refresh_respects_sign_out_and_removal() {
        let hub = crate::hub::Hub::default();
        let mut a = info(Some("1"), Some(true), &["one"]);
        a.limits = quota(20.0);
        a.accounts = vec![account("work", 30.0), account("removed", 70.0)];
        let before = vec![a];
        let mut live = before.clone();
        live[0].limits = quota(40.0);
        live[0].accounts[0].limits = quota(50.0);
        hub.change(protocol::Change::Agents { agents: live });
        let mut checked = before.clone();
        checked[0].signed_in = Some(false);
        checked[0].accounts[0].signed_in = Some(false);
        checked[0].accounts.pop();
        hub.checked_agents(&before, &mut checked);
        assert_eq!(hub.agents(), checked);
        assert!(checked[0].limits.is_empty());
        assert_eq!(checked[0].accounts.len(), 1);
        assert!(checked[0].accounts[0].limits.is_empty());
    }

    #[test]
    fn a_new_acp_session_clears_the_previous_sign_in_request() {
        let kind = AgentKind::Acp(protocol::AcpId::new("example").unwrap());
        let mut old = agents::unasked(kind, None, true);
        old.found = true;
        old.version = Some("1".into());
        old.signed_in = Some(false);
        let mut new = old.clone();
        new.signed_in = None;
        settle(&mut new, &old);
        assert_ne!(new.signed_in, Some(false));
    }

    #[test]
    fn a_failed_or_disabled_acp_agent_does_not_inherit_ready_status() {
        let kind = AgentKind::OpenCode;
        let mut old = agents::unasked(kind, None, true);
        old.found = true;
        old.version = Some("1".into());
        old.signed_in = Some(true);
        for on in [true, false] {
            let mut new = agents::unasked(kind, None, on);
            new.found = true;
            if on {
                new.acp.as_mut().unwrap().trouble = Some("Cannot start a chat".into());
            }
            settle(&mut new, &old);
            assert!(new.version.is_none() && new.signed_in.is_none());
        }
    }

    #[test]
    fn a_reset_used_during_a_check_stays_used() {
        let saved = |count| {
            Some(protocol::Resets {
                count,
                ..Default::default()
            })
        };
        let mut before = info(Some("1.1"), Some(true), &["a"]);
        before.accounts.push(account("work", 80.0));
        (before.resets, before.accounts[0].resets) = (saved(2), saved(1));
        let mut live = before.clone();
        (live.resets, live.accounts[0].resets) = (saved(1), None);
        // The check asked before the use, and is ready after it.
        let mut checked = before.clone();
        reconcile_limits(&mut checked, &[before.clone()], &[live]);
        assert_eq!(
            (checked.resets, checked.accounts.remove(0).resets),
            (saved(1), None)
        );
        // Without a use, what the check found counts.
        let mut checked = before.clone();
        checked.resets = None;
        reconcile_limits(&mut checked, &[before.clone()], &[before.clone()]);
        assert_eq!(checked.resets, None);
        // A check without an answer says nothing about them.
        let mut silent = info(Some("1.1"), None, &[]);
        settle(&mut silent, &before);
        assert_eq!(silent.resets, saved(2));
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
