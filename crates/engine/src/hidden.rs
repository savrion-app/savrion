//! The only place that starts programs. The tests and `apps/desktop` use this file too.

use std::ffi::OsStr;
use std::process::Command;

/// A program without a window of its own gets a new terminal for each program it starts, unless it says this.
#[cfg(windows)]
pub const NO_TERMINAL: u32 = 0x0800_0000;

pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, NO_TERMINAL);
    computer::equip(&mut c);
    c
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn look(folder: &Path, found: &mut Vec<String>) {
        for file in std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
        {
            let name = file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if file.is_dir() && name != "target" {
                look(&file, found);
            } else if name.ends_with(".rs") && name != "hidden.rs" {
                let text = std::fs::read_to_string(&file).unwrap();
                let starts = |l: &&str| l.contains(concat!("Command", "::new"));
                found.extend(
                    text.lines()
                        .filter(starts)
                        .map(|l| format!("{}: {}", file.display(), l.trim())),
                );
            }
        }
    }

    #[test]
    fn programs_are_started_nowhere_else() {
        let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut found = vec![];
        look(engine, &mut found);
        look(&engine.join("../../apps/desktop"), &mut found);
        assert!(found.is_empty(), "use `hidden::command`: {found:#?}");
    }
}
