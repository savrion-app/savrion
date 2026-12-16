//! An API key for Claude in the environment of this computer. Outside a terminal Claude always takes it when it's there,
//! also when the user has a plan, and then every message costs money on top of the plan. So the plan goes first, until
//! the user chooses the key. The value of the key is never looked at: only whether there is one.

use protocol::AgentKey;
use std::ffi::OsString;
use std::sync::{Mutex, PoisonError};

const KEY: &str = "ANTHROPIC_API_KEY";

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Known {
    /// What the user chose.
    chosen: Option<bool>,
    /// There is a sign-in with a plan too. None: nobody looked yet.
    plan: Option<bool>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    chosen: None,
    plan: None,
});

fn known() -> Known {
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the user chose, as the engine keeps it. From now on new starts of Claude go by it.
pub fn use_key(chosen: Option<bool>) {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner).chosen = chosen;
}

pub(crate) fn found_plan(plan: bool) {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner).plan = Some(plan);
}

/// There is a key that Claude would take. With an address of its own the key belongs to that address, and the plan
/// doesn't work there, so then it's what the user wants.
fn there(get: impl Fn(&str) -> Option<OsString>) -> bool {
    let set = |name: &str| get(name).is_some_and(|v| !v.is_empty());
    // Started from inside Claude Code: what's there belongs to that session, and is left out anyway.
    set(KEY) && !set("ANTHROPIC_BASE_URL") && !set("CLAUDECODE")
}

/// A key that Claude took, and that the window doesn't speak about yet.
pub(crate) fn untold() -> bool {
    untold_by(env)
}

fn untold_by(get: impl Fn(&str) -> Option<OsString>) -> bool {
    !own_address(&get) && !there(get)
}

fn own_address(get: impl Fn(&str) -> Option<OsString>) -> bool {
    let set = |name: &str| get(name).is_some_and(|v| !v.is_empty());
    // One that came from Claude Code itself is left out, as in `there`.
    set("ANTHROPIC_BASE_URL") && !set("CLAUDECODE")
}

pub(crate) fn elsewhere() -> bool {
    own_address(env)
}

fn out(known: Known) -> bool {
    known.plan == Some(true) && known.chosen != Some(true)
}

fn env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// Nobody looked yet whether there is a plan beside the key.
pub(crate) fn must_look() -> bool {
    there(env) && known().plan.is_none()
}

/// The name to leave out of Claude's environment.
pub(crate) fn left_out() -> Option<&'static str> {
    (there(env) && out(known())).then_some(KEY)
}

pub(crate) const fn name() -> &'static str {
    KEY
}

/// For the window. None: there is no key to speak about.
pub(crate) fn info() -> Option<AgentKey> {
    there(env).then(|| of(known()))
}

fn of(known: Known) -> AgentKey {
    AgentKey {
        plan: known.plan == Some(true),
        used: !out(known),
        chosen: known.chosen.is_some(),
    }
}

/// `claude auth status` without the key. A sign-in with another key isn't a plan.
pub(crate) fn is_plan(status: &serde_json::Value) -> bool {
    status["loggedIn"] == true
        && matches!(
            status["authMethod"].as_str(),
            Some("claude.ai" | "oauth_token")
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_key_for_claude_itself_counts() {
        let with = |set: &'static [(&str, &str)]| {
            there(move |n| {
                let found = set.iter().find(|(name, _)| *name == n);
                found.map(|(_, v)| OsString::from(v))
            })
        };
        assert!(with(&[(KEY, "x")]));
        assert!(!with(&[]) && !with(&[(KEY, "")]));
        assert!(!with(&[(KEY, "x"), ("ANTHROPIC_BASE_URL", "http://gate")]));
        assert!(!with(&[(KEY, "x"), ("CLAUDECODE", "1")]));
    }

    /// Who pays at an address of its own, such as the one of a company, is not for us to say.
    #[test]
    fn a_key_for_another_address_isnt_about_money() {
        let with = |set: &'static [(&str, &str)]| {
            untold_by(move |n| {
                let found = set.iter().find(|(name, _)| *name == n);
                found.map(|(_, v)| OsString::from(v))
            })
        };
        assert!(with(&[]));
        assert!(!with(&[(KEY, "x")]));
        assert!(!with(&[(KEY, "x"), ("ANTHROPIC_BASE_URL", "http://gate")]));
        assert!(!with(&[("ANTHROPIC_BASE_URL", "http://gate")]));
        assert!(with(&[("ANTHROPIC_BASE_URL", "x"), ("CLAUDECODE", "1")]));
    }

    #[test]
    fn the_plan_goes_first_until_the_user_chooses_the_key() {
        let k = |plan, chosen| of(Known { plan, chosen });
        let is = |plan, used, chosen| AgentKey { plan, used, chosen };
        // Without a plan there is nothing else, so it isn't taken away.
        assert_eq!(k(Some(false), None), is(false, true, false));
        assert_eq!(k(Some(false), Some(false)), is(false, true, true));
        assert_eq!(k(None, None), is(false, true, false));
        assert_eq!(k(Some(true), None), is(true, false, false));
        assert_eq!(k(Some(true), Some(false)), is(true, false, true));
        assert_eq!(k(Some(true), Some(true)), is(true, true, true));
    }

    #[test]
    fn another_key_is_no_plan() {
        // As Claude Code 2.1.206 writes it.
        for (status, plan) in [
            (json!({ "loggedIn": true, "authMethod": "claude.ai" }), true),
            (json!({ "loggedIn": true, "authMethod": "api_key" }), false),
            (json!({ "loggedIn": false, "authMethod": "none" }), false),
            (json!(null), false),
        ] {
            assert_eq!(is_plan(&status), plan, "{status}");
        }
    }
}
