use std::ffi::OsStr;
use std::process::Command;

/// A caller such as a Git hook can redirect even a local commit to a different
/// repository. Only the settings chosen by this fixture should reach its children.
pub fn isolate(command: &mut Command, settings: impl AsRef<OsStr>) {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command.env("GIT_CONFIG_GLOBAL", settings).env("GIT_CONFIG_NOSYSTEM", "1");
}
