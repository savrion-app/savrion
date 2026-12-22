//! Windows starts no program in a folder whose path has 259 characters or more, and then only says "The directory name is
//! invalid". That setting for long paths doesn't change it.

use std::path::Path;

const LONGEST: usize = 258;

/// What a failed start in this folder says: `text`, or that the path is why.
pub fn or_too_long(text: &str, cwd: &Path) -> String {
    let long = cwd.to_string_lossy().encode_utf16().count();
    if !cfg!(windows) || long <= LONGEST {
        return text.into();
    }
    format!(
        "{text} The path of its folder has {long} characters, and Windows allows {LONGEST}. Move the project to a folder \
         with a shorter path."
    )
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A real folder with a path of this length.
    fn folder(top: &Path, long: usize) -> PathBuf {
        let mut path = top.to_string_lossy().into_owned();
        while path.len() + 102 < long {
            path += &format!("\\{}", "a".repeat(100));
        }
        path += &format!("\\{}", "b".repeat(long - path.len() - 1));
        std::fs::create_dir_all(format!(r"\\?\{path}")).unwrap();
        path.into()
    }

    #[test]
    fn a_path_is_only_blamed_when_windows_refuses_it() {
        let top = tempfile::tempdir().unwrap();
        let cmd = crate::pty::shell("cmd").0;
        for (long, starts) in [(LONGEST, true), (LONGEST + 1, false), (300, false)] {
            let cwd = folder(top.path(), long);
            let mut c = crate::job::command(&cmd);
            let ran = c
                .args(["/c", "exit"])
                .current_dir(&cwd)
                .as_std_mut()
                .status();
            assert_eq!(ran.is_ok(), starts, "{long}: {ran:?}");
            let text = or_too_long("It can't start.", &cwd);
            assert_eq!(text == "It can't start.", starts, "{text}");
            let opened = crate::pty::open(&cwd, &[], (80, 24), "cmd");
            assert_eq!(opened.is_ok(), starts, "a terminal, {long}");
        }
        std::fs::remove_dir_all(format!(r"\\?\{}", top.path().display())).unwrap();
    }
}
