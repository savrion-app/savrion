//! The folder where a task without a copy works: the project's own, or one that is made for a chat without a project.
//!
//! A chat gets `Documents\Savrion\<its title>`: a place that everybody finds without Savrion, that a backup takes along, and
//! that isn't Savrion's own data, so nothing there goes when Savrion goes. An agent can't start in a folder that doesn't
//! exist. So it's there from the beginning, but hidden until there is a file in it, and it goes again when there never was one.

use crate::engine::Engine;
use crate::problem;
use git::Desk;
use protocol::*;
use std::fs;
use std::path::{Path, PathBuf};

/// Gives the folder. Nothing of the user's changes.
pub fn sit(e: &Engine, task: &Task) -> Result<PathBuf, Problem> {
    let (key, top) = match task.works {
        WorksIn::Alone => (&task.id, make(e, task)?),
        _ => {
            let project = e.hub.project(&task.project);
            let project = project.ok_or_else(|| problem("This project is gone.", None))?;
            (&task.project, PathBuf::from(project.folder))
        }
    };
    // Nothing that a chat makes is ever started as a program of ours.
    computer::keep_out(&top);
    let desk = Desk {
        key: key.clone(),
        top: top.clone(),
    };
    e.git.sit(&desk, &task.id)?;
    Ok(top)
}

/// Where the folders of chats are. Tests and a second Savrion never use the user's own documents.
fn home(e: &Engine) -> Result<PathBuf, Problem> {
    let var = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(home) = var("SAVRION_FILES") {
        return Ok(home);
    }
    if var("SAVRION_DATA").is_some() || e.fake {
        return Ok(e.data.join("chats made"));
    }
    let text = "Savrion can't find your Documents folder. Choose a folder for this chat instead.";
    documents()
        .map(|d| d.join("Savrion"))
        .ok_or_else(|| problem(text, None))
}

fn make(e: &Engine, task: &Task) -> Result<PathBuf, Problem> {
    let home = home(e)?;
    let failed = |e: std::io::Error| {
        problem(
            "Savrion can't make a folder for this chat.",
            Some(e.to_string()),
        )
    };
    fs::create_dir_all(&home).map_err(failed)?;
    let name = named(&task.title);
    let tries = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name} {n}")));
    for name in tries {
        let folder = home.join(name);
        match fs::create_dir(&folder) {
            Ok(()) => {
                hide(&folder, true);
                return Ok(folder);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    unreachable!("there is always a next number")
}

/// A title as the name of a folder on every system.
fn named(title: &str) -> String {
    let good = |c: char| {
        if c.is_control() || "<>:\"/\\|?*".contains(c) {
            ' '
        } else {
            c
        }
    };
    let clean: String = title.chars().map(good).collect();
    let mut name = String::new();
    for word in clean.split_whitespace() {
        if name.chars().count() + word.chars().count() > 40 && !name.is_empty() {
            break;
        }
        if !name.is_empty() {
            name.push(' ');
        }
        name.extend(word.chars().take(40));
    }
    let name = name
        .trim_matches(|c: char| c == '.' || c == '…' || c.is_whitespace())
        .to_string();
    if name.is_empty() || agents::is_device(&name) {
        "Chat".into()
    } else {
        name
    }
}

/// If there is anything in it. Then everybody may see the folder.
pub fn show(folder: &Path) -> bool {
    let some = fs::read_dir(folder).is_ok_and(|mut d| d.next().is_some());
    if some {
        hide(folder, false);
    }
    some
}

/// Takes the folder of a chat away when there is nothing in it. `remove_dir` can't take a file along.
pub fn tidy(folder: &Path) {
    let _ = fs::remove_dir(folder);
}

#[cfg(windows)]
fn hide(folder: &Path, hidden: bool) {
    use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
    let Ok(is) = fs::symlink_metadata(folder).map(|m| m.file_attributes()) else {
        return;
    };
    let goal = if hidden {
        is | FILE_ATTRIBUTE_HIDDEN
    } else {
        is & !FILE_ATTRIBUTE_HIDDEN
    };
    if goal != is {
        let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a path that ends in 0. When it fails the folder is only seen too early.
        unsafe { SetFileAttributesW(name.as_ptr(), goal) };
    }
}

#[cfg(not(windows))]
fn hide(_: &Path, _: bool) {}

/// Where the user really has their documents: often in OneDrive, or on another disk.
#[cfg(windows)]
fn documents() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath};
    let mut name = std::ptr::null_mut();
    // SAFETY: Windows gives a text that ends in 0, and we give it back after reading it.
    unsafe {
        let code = SHGetKnownFolderPath(&FOLDERID_Documents, 0, std::ptr::null_mut(), &mut name);
        let found = (code == 0 && !name.is_null()).then(|| {
            let len = (0..).take_while(|i| *name.add(*i) != 0).count();
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(name, len))
        });
        CoTaskMemFree(name.cast());
        found.filter(|f| !f.is_empty()).map(PathBuf::from)
    }
}

#[cfg(not(windows))]
fn documents() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let home = var("HOME")?;
    if cfg!(target_os = "macos") {
        // The Finder only shows it in another language.
        return Some(home.join("Documents"));
    }
    let settings = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let said = fs::read_to_string(settings.join("user-dirs.dirs")).unwrap_or_default();
    Some(said_documents(&said, &home).unwrap_or_else(|| home.join("Documents")))
}

/// What a Linux says about it: `XDG_DOCUMENTS_DIR="$HOME/Documenten"`, or a whole path. None: nothing, or the home folder
/// itself, which means that there is none. https://www.freedesktop.org/wiki/Software/xdg-user-dirs/
#[cfg(any(test, not(windows)))]
fn said_documents(text: &str, home: &Path) -> Option<PathBuf> {
    let line = |l: &str| {
        Some(
            l.trim()
                .strip_prefix("XDG_DOCUMENTS_DIR=")?
                .trim()
                .to_string(),
        )
    };
    let said = text.lines().filter_map(line).next_back()?;
    let mut said = said.strip_prefix('"')?.strip_suffix('"')?.to_string();
    for sign in ['"', '$', '`', '\\'] {
        said = said.replace(&format!("\\{sign}"), &sign.to_string());
    }
    let folder = match said.strip_prefix("$HOME") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => home.join(rest.trim_matches('/')),
        _ if said.starts_with('/') => PathBuf::from(said.trim_end_matches('/')),
        _ => return None,
    };
    let same = folder.components().eq(home.components());
    (!same && !folder.as_os_str().is_empty()).then_some(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_a_good_name_for_a_folder() {
        for (title, name) in [
            (
                "Write a letter to my landlord",
                "Write a letter to my landlord",
            ),
            ("  what: is <this>? a/b\\c…", "what is this a b c"),
            ("..", "Chat"),
            ("con", "Chat"),
            ("", "Chat"),
        ] {
            assert_eq!(named(title), name);
        }
        assert!(named(&"word ".repeat(40)).chars().count() <= 41);
        assert_eq!(named(&"x".repeat(300)).len(), 40);
    }

    #[test]
    fn a_linux_says_where_the_documents_are() {
        let home = Path::new("/home/me");
        for (text, is) in [
            (
                "# a line\nXDG_DOCUMENTS_DIR=\"$HOME/Documenten\"\n",
                Some("/home/me/Documenten"),
            ),
            (
                "XDG_DOCUMENTS_DIR=\"/data/My \\\"own\\\" files/\"",
                Some("/data/My \"own\" files"),
            ),
            (
                "XDG_DOCUMENTS_DIR=\"$HOME/A\"\nXDG_DOCUMENTS_DIR=\"$HOME/B\"",
                Some("/home/me/B"),
            ),
            (
                "#XDG_DOCUMENTS_DIR=\"$HOME/Nee\"\nXDG_MUSIC_DIR=\"$HOME/Muziek\"",
                None,
            ),
            // Switched off, not whole, or from another user.
            ("XDG_DOCUMENTS_DIR=\"$HOME/\"", None),
            ("XDG_DOCUMENTS_DIR=\"$HOME\"", None),
            ("XDG_DOCUMENTS_DIR=\"Documenten\"", None),
            ("XDG_DOCUMENTS_DIR=\"$HOMES/x\"", None),
            ("XDG_DOCUMENTS_DIR=$HOME/x", None),
            ("", None),
        ] {
            assert_eq!(said_documents(text, home), is.map(PathBuf::from), "{text}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_documents_folder_is_found() {
        assert!(documents().unwrap().is_absolute());
    }
}
