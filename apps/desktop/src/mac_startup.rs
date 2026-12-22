//! Starting at sign-in on a Mac: a file for launchd in the user's own `Library/LaunchAgents`. Settings of macOS shows it under
//! Login Items, where it can be switched off too. Nothing is loaded now: launchd reads the file at the next sign-in.
//! Only our own exact file is read or taken away.

use super::{Kept, QUIET};
use std::io;
use std::path::{Path, PathBuf};

const NAME: &str = "dev.savrion.desktop.plist";
const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>dev.savrion.desktop</string>
	<key>AssociatedBundleIdentifiers</key>
	<string>dev.savrion.desktop</string>
	<key>ProgramArguments</key>
	<array>
		<string>"#;
/// Without `AbandonProcessGroup` launchd would end the engine, and every agent, when the window ends.
const TAIL: &str = r#"</string>
		<string>--tray</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>AbandonProcessGroup</key>
	<true/>
</dict>
</plist>
"#;

pub struct Agent(PathBuf);

/// None: no home folder, or this copy doesn't stay where it is.
#[cfg(target_os = "macos")]
pub fn user() -> Option<Box<dyn Kept>> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let exe = std::env::current_exe().ok()?;
    (home.is_absolute() && stays(&exe)).then(|| Box::new(Agent::of(&home)) as Box<dyn Kept>)
}

/// macOS runs an app that was downloaded and never moved from a folder that is gone afterwards, and a disk image is gone too.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn stays(exe: &Path) -> bool {
    !exe.starts_with("/Volumes")
        && !exe
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation")
}

impl Agent {
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    fn of(home: &Path) -> Self {
        Self(home.join("Library/LaunchAgents"))
    }

    fn write(&self, line: Option<&str>) -> io::Result<()> {
        let file = self.0.join(NAME);
        let Some(line) = line else {
            return match self.line() {
                Some(_) => std::fs::remove_file(file),
                // Not there, or not ours.
                None => Ok(()),
            };
        };
        let exe = program(line)
            .ok_or_else(|| io::Error::other("The program folder name can’t be used here."))?;
        if self.line().is_none() && file.exists() {
            return Err(io::Error::other(
                "Another file with the name of Savrion is already in Library/LaunchAgents.",
            ));
        }
        std::fs::create_dir_all(&self.0)?;
        computer::save(&file, format!("{HEAD}{}{TAIL}", escaped(exe)).as_bytes())
    }
}

/// The program in `"/Applications/…/savrion" --tray`.
fn program(line: &str) -> Option<&str> {
    let exe = line
        .strip_prefix('"')?
        .strip_suffix(&format!("\" {QUIET}"))?;
    (exe.starts_with('/') && !exe.contains('"') && !exe.chars().any(char::is_control))
        .then_some(exe)
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn plain(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

impl Kept for Agent {
    fn line(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.0.join(NAME)).ok()?;
        let exe = plain(text.strip_prefix(HEAD)?.strip_suffix(TAIL)?);
        let line = format!("\"{exe}\" {QUIET}");
        program(&line).is_some().then_some(line)
    }
    fn keep(&self, line: Option<&str>) -> Result<(), String> {
        self.write(line).map_err(|e| e.to_string())
    }
    fn refused(&self) -> bool {
        false
    }
    fn allow(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup::{on, set};

    const EXE: &str = "/Applications/Savrion & <co>.app/Contents/MacOS/savrion";

    #[test]
    fn only_a_yes_makes_the_file_and_a_no_takes_it_away() {
        let home = tempfile::tempdir().unwrap();
        let (k, file) = (
            Agent::of(home.path()),
            home.path().join("Library/LaunchAgents").join(NAME),
        );
        assert!(!on(&k));
        set(&k, Path::new(EXE), false).unwrap();
        assert!(!home.path().join("Library").exists(), "a no makes nothing");
        set(&k, Path::new(EXE), true).unwrap();
        assert!(on(&k));
        assert_eq!(k.line().unwrap(), format!("\"{EXE}\" --tray"));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(
            "<string>/Applications/Savrion &amp; &lt;co&gt;.app/Contents/MacOS/savrion</string>"
        ));
        #[cfg(target_os = "macos")]
        {
            let read = |args: &[&str]| {
                crate::hidden::command("plutil")
                    .args(args)
                    .arg(&file)
                    .output()
                    .unwrap()
            };
            assert!(read(&["-lint"]).status.success());
            let first = read(&["-extract", "ProgramArguments.0", "raw", "-o", "-"]);
            assert_eq!(String::from_utf8_lossy(&first.stdout).trim(), EXE);
        }
        set(&k, Path::new(EXE), false).unwrap();
        assert!(!file.exists() && !on(&k));
    }

    /// The program was moved, so the file follows. A second Savrion leaves it alone as long as the first is there.
    #[test]
    #[cfg(unix)]
    fn it_follows_a_program_that_moved() {
        use crate::startup::follow;
        let home = tempfile::tempdir().unwrap();
        let k = Agent::of(home.path());
        let first = home.path().join("first");
        std::fs::write(&first, "").unwrap();
        set(&k, &first, true).unwrap();
        follow(&k, Path::new(EXE));
        assert_eq!(k.line().unwrap(), format!("\"{}\" --tray", first.display()));
        std::fs::remove_file(&first).unwrap();
        follow(&k, Path::new(EXE));
        assert_eq!(k.line().unwrap(), format!("\"{EXE}\" --tray"));
    }

    #[test]
    fn a_file_that_is_not_ours_stays() {
        let home = tempfile::tempdir().unwrap();
        let (k, file) = (
            Agent::of(home.path()),
            home.path().join("Library/LaunchAgents").join(NAME),
        );
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "mine").unwrap();
        assert!(!on(&k));
        assert!(set(&k, Path::new(EXE), true).is_err());
        set(&k, Path::new(EXE), false).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    }

    #[test]
    fn a_copy_that_goes_away_is_never_started_again() {
        assert!(stays(Path::new(EXE)));
        assert!(!stays(Path::new(
            "/Volumes/Savrion/Savrion.app/Contents/MacOS/savrion"
        )));
        assert!(!stays(Path::new(
            "/private/var/folders/x/T/AppTranslocation/1/d/Savrion.app/Contents/MacOS/savrion"
        )));
        for bad in [
            "savrion\" --tray",
            "\"rel/savrion\" --tray",
            "\"/a\nb\" --tray",
            "\"/a\"",
        ] {
            assert_eq!(program(bad), None, "{bad}");
        }
    }
}
