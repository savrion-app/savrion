//! The only place in this crate that starts a program.

use std::ffi::OsStr;
use std::process::Command;

/// A program without a window of its own gets a new terminal on the user's screen, unless it says this.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    computer::equip(&mut c);
    c
}

#[cfg(test)]
mod tests {
    #[test]
    fn programs_are_started_nowhere_else() {
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for dir in ["src", "tests", "examples"] {
            for file in std::fs::read_dir(top.join(dir)).unwrap().flatten().filter(|f| f.file_name() != "hidden.rs") {
                let text = std::fs::read_to_string(file.path()).unwrap();
                assert!(!text.contains(concat!("Command", "::new")), "use `hidden::command` in {:?}", file.path());
            }
        }
    }
}
