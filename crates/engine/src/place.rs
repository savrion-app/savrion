//! Where the engine and the window find each other. `apps/desktop` uses this file too.

use std::path::{Path, PathBuf};

/// The folder for everything Savrion keeps. Never inside a project.
pub fn data() -> PathBuf {
    let var = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let folder = var("SAVRION_DATA").unwrap_or_else(|| {
        if cfg!(windows) {
            var("LOCALAPPDATA")
                .unwrap_or_else(std::env::temp_dir)
                .join("Savrion")
        } else {
            var("HOME")
                .unwrap_or_else(std::env::temp_dir)
                .join(".savrion")
        }
    });
    std::path::absolute(&folder).unwrap_or(folder)
}

/// The engine writes this file when it's ready: the name of its pipe and the secret, one per line.
/// Both are new at every start, so no other program can take the name first.
pub fn address(data: &Path) -> PathBuf {
    data.join("engine.address")
}
