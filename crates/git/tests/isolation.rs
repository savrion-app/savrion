//! A build launched from a Git hook can inherit both a repository and configuration overrides.
mod common;

use common::{own_settings, program};
use std::fs;

#[test]
fn inherited_git_settings_are_not_test_fixtures() {
    const PROBE: &str = "SAVRION_TEST_INHERITED_GIT";
    let redirected = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_CONFIG", "GIT_CONFIG_COUNT"];
    if let Some(sentinel) = std::env::var_os(PROBE) {
        own_settings();
        assert!(std::env::var_os("GIT_CONFIG_GLOBAL").is_some_and(|p| p != sentinel));
        assert!(std::env::var_os("GIT_CONFIG_NOSYSTEM").is_some_and(|v| v == "1"));
        let git = program("git");
        for name in redirected {
            assert!(git.get_envs().any(|(key, value)| key == name && value.is_none()), "{name} still inherited");
        }
        return;
    }

    // Set the overrides only on a fresh process, before its first call to own_settings.
    let tmp = tempfile::tempdir().unwrap();
    let sentinel = tmp.path().join("caller.config");
    fs::write(&sentinel, "untouched").unwrap();
    let out = program(std::env::current_exe().unwrap())
        .args(["--exact", "inherited_git_settings_are_not_test_fixtures", "--nocapture"])
        .env(PROBE, &sentinel)
        .env("SAVRION_TEST", "1")
        .env("GIT_CONFIG_GLOBAL", &sentinel)
        .env_remove("GIT_CONFIG_NOSYSTEM")
        .envs(redirected.map(|key| (key, &sentinel)))
        .output()
        .unwrap();
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "untouched");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
