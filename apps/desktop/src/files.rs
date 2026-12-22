//! Files that the page may reach: pictures that were pasted and pictures in a task's copy, read only, and Explorer at a
//! file of a project or a copy. Never anything else, and never through a link that leads out.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// A picture larger than this isn't shown in the window.
pub const LARGEST_PICTURE: u64 = 25 << 20;

/// What the page asks for with `http://pic.localhost/files/<id>/<name>` or `http://pic.localhost/copies/<task>/<path>`:
/// the bytes and their type. None: it isn't a picture that the page may see. `works_in`: the folder of a task.
pub fn picture(
    data: &Path,
    url_path: &str,
    works_in: impl Fn(&str) -> Option<PathBuf>,
) -> Option<(Vec<u8>, &'static str)> {
    let parts: Vec<String> = url_path
        .trim_start_matches('/')
        .split('/')
        .map(decode)
        .collect::<Option<_>>()?;
    let (top, rest) = match parts.as_slice() {
        [kind, id, rest @ ..] if kind == "files" && is_id(id) => {
            (data.join("files").join(id), rest)
        }
        [kind, id, rest @ ..] if kind == "copies" && is_id(id) => (works_in(id)?, rest),
        _ => return None,
    };
    // Speech that Savrion had made is only among its own files.
    let sound =
        || (top.starts_with(data.join("files")) && is_sound(rest.last()?)).then_some("audio/mpeg");
    let kind = shown_as(rest.last()?).or_else(sound)?;
    let (open, size) = opened(&top, rest)?;
    // The size first: a huge file would fill the memory before anything is shown.
    if size > LARGEST_PICTURE {
        return None;
    }
    let mut bytes = vec![];
    (&open).take(LARGEST_PICTURE).read_to_end(&mut bytes).ok()?;
    Some((bytes, kind))
}

/// A file under `top` that the page may look at, opened, and how large it is. None: it isn't really there, or it's reached
/// through a link.
pub fn opened(top: &Path, parts: &[String]) -> Option<(File, u64)> {
    let file = inside(top, parts)?;
    // Asked before the file is opened: a link can lead to another computer, and only opening it tells that computer.
    if through_a_link(top, parts) {
        return None;
    }
    let open = File::open(&file).ok()?;
    let meta = open.metadata().ok()?;
    (really_inside(&open, &file, top) && meta.is_file()).then_some((open, meta.len()))
}

/// Whether a part of the path under `top` is a link or a junction. What stands above `top` is the user's own choice.
fn through_a_link(top: &Path, parts: &[String]) -> bool {
    links(top, parts).next().is_some()
}

fn links(top: &Path, parts: &[String]) -> impl Iterator<Item = PathBuf> {
    let mut at = top.to_path_buf();
    parts.iter().filter_map(move |name| {
        at.push(name);
        let link = std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_symlink());
        link.then(|| at.clone())
    })
}

/// A link to another computer. Even asking where it ends would tell that computer who you are.
fn far(link: &Path) -> bool {
    let to = std::fs::read_link(link).unwrap_or_default();
    let to = to.to_string_lossy().replace('/', r"\");
    let here = to
        .strip_prefix(r"\\?\")
        .is_some_and(|t| t.get(1..2) == Some(":"));
    cfg!(windows) && to.starts_with(r"\\") && !here
}

/// What the user picked with + or dropped on the window, as Windows handed it to us: never a path from the page or from
/// an agent. A picture is copied into the folder of pasted files, like `file.keep` does, so the page may show it and the
/// agent gets what the user saw, even if the original changes or goes. Anything else keeps its own path, and so does a
/// picture that can't be copied (the message then only shows its name, as before).
pub fn keep_chosen(data: &Path, chosen: &[PathBuf]) -> Vec<String> {
    chosen
        .iter()
        .map(|path| keep_picture(data, path).unwrap_or_else(|| path.clone()))
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

fn keep_picture(data: &Path, path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    kind_of(name.to_str()?)?;
    let mut from = File::open(path).ok()?;
    if !from.metadata().ok()?.is_file() {
        return None;
    }
    let dir = new_folder(&data.join("files"))?;
    let kept = dir.join(name);
    let copied = File::create_new(&kept).and_then(|mut to| std::io::copy(&mut from, &mut to));
    match copied {
        Ok(_) => Some(kept),
        Err(_) => {
            let _ = std::fs::remove_dir_all(&dir);
            None
        }
    }
}

/// A new folder with an id of letters and digits, as the page needs (`is_id`). The engine removes it after 30 days
/// when it was never sent, by its age, so the id itself means nothing.
fn new_folder(files: &Path) -> Option<PathBuf> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::fs::create_dir_all(files).ok()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    for _ in 0..100 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = files.join(format!("P{now:X}{:X}N{n:X}", std::process::id()));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Some(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// The name to begin with in the Save dialog: the last part of the address of a picture that `picture` gives.
pub fn name_in(url_path: &str) -> Option<String> {
    decode(url_path.rsplit('/').next()?).filter(|n| ordinary(n))
}

/// Puts a picture where the user chose. Under another name first, so half a picture never takes the place of a whole one.
pub fn put(bytes: &[u8], to: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let half = to.with_file_name(format!(".savrion-{}.part", std::process::id()));
    let written = File::create_new(&half)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&half, to));
    if written.is_err() {
        let _ = std::fs::remove_file(&half);
    }
    written
}

/// The last part of a name that the page gives for a new file, without what a file name can't have.
pub fn only_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let kept: String = last
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c))
        .take(120)
        .collect();
    match kept.trim_matches([' ', '.']) {
        "" => "Chat.md".into(),
        kept => kept.into(),
    }
}

/// How a file of a copy may be opened. The agent wrote it, so Windows' own program for it could run it: only plain kinds
/// get that. Other text goes to Notepad, which only shows it. The rest is only shown in Explorer.
#[derive(Debug, PartialEq)]
pub enum Opening {
    Plain(PathBuf),
    Notepad(PathBuf),
    Folder(PathBuf),
}

impl Opening {
    pub fn path(&self) -> &Path {
        match self {
            Opening::Plain(p) | Opening::Notepad(p) | Opening::Folder(p) => p,
        }
    }
}

/// Kinds that their usual program only shows: text, pictures, PDF and Office files that can't hold macros.
const PLAIN: &[&str] = &[
    "txt", "md", "markdown", "log", "csv", "tsv", "json", "yaml", "yml", "toml", "png", "jpg",
    "jpeg", "gif", "webp", "bmp", "pdf", "docx", "xlsx", "pptx",
];

/// Sound and film: their usual program plays them. Not lists such as `.m3u` and not `.wmv` or `.wma`: those can tell a
/// player to go to an address. A `.zip` isn't here either. Opening it runs nothing, but what is in it lost every mark that
/// it came from an agent, so one more click on `invoice.pdf.exe` in there would start it without a question. It's only
/// shown in its folder.
const MEDIA: &[&str] = &[
    "mp4", "m4v", "mov", "webm", "mkv", "avi", "mp3", "wav", "m4a", "aac", "ogg", "oga", "opus",
    "flac",
];

/// Named as sound or film, but a program inside. Windows goes by the name, other systems can look at what is in it.
fn is_program(path: &Path) -> bool {
    let mut start = [0; 4];
    let read = File::open(path).and_then(|mut f| f.read(&mut start));
    // What can't be read isn't trusted either.
    read.is_err() || starts_program(&start)
}

pub fn starts_program(start: &[u8; 4]) -> bool {
    start.starts_with(b"MZ")
        || start.starts_with(b"#!")
        || start == b"\x7fELF"
        || matches!(
            u32::from_be_bytes(*start),
            0xfeed_face | 0xfeed_facf | 0xcefa_edfe | 0xcffa_edfe | 0xcafe_babe
        )
}

/// A letter, a sheet, a picture, sound or film has a program of its own. In an editor for code it would only be signs.
pub fn not_text(found: &Path) -> bool {
    const KINDS: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "pdf", "docx", "xlsx", "pptx",
    ];
    found
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|e| KINDS.contains(&e.as_str()) || MEDIA.contains(&e.as_str()))
}

/// The file when it may open in the program that belongs to it: what `opening` calls plain, and a web page, which a
/// browser shows. Nothing that Windows could run, so no `.hta`, no script, no macros.
pub fn own_program(top: &Path, path: &str) -> Option<PathBuf> {
    match opening(top, path)? {
        Opening::Plain(found) => Some(found),
        Opening::Notepad(found) if !editor_special(top, &found) => found
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["html", "htm"].contains(&e.to_ascii_lowercase().as_str()))
            .then_some(found),
        _ => None,
    }
}

/// Text that Windows treats as a way to somewhere else. Not even Notepad gets these.
const SHORTCUTS: &[&str] = &["lnk", "url", "pif", "scf", "website", "appref-ms"];

/// A file of the copy at `path` (from its top, with `/`), and how it may be opened. None: it isn't a plain file inside
/// the copy (a link, a folder, a stream like `a.txt:b.exe`, a way out).
pub fn opening(top: &Path, path: &str) -> Option<Opening> {
    let found = find(top, path)?;
    let meta = std::fs::symlink_metadata(&found).ok()?;
    if !meta.is_file() {
        return None;
    }
    let special = editor_special(top, &found);
    let found = plain(&found);
    let kind = found
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    // Its usual program can be the editor itself, so a file that tells an editor what to run only goes to Notepad.
    // Text that is called sound or film is a list for a player, with addresses in it.
    let plays =
        || MEDIA.contains(&kind.as_str()) && !is_program(&found) && !looks_like_text(&found);
    Some(if (PLAIN.contains(&kind.as_str()) || plays()) && !special {
        Opening::Plain(found)
    } else if !SHORTCUTS.contains(&kind.as_str()) && looks_like_text(&found) {
        Opening::Notepad(found)
    } else {
        Opening::Folder(found)
    })
}

/// Folders and kinds that tell an editor what to run, such as tasks when a folder opens. These never go to VS Code
/// or Cursor, not even as text.
const EDITOR_FOLDERS: &[&str] = &[
    ".vscode",
    ".idea",
    ".devcontainer",
    ".fleet",
    ".zed",
    ".cursor",
    ".theia",
    ".vs",
];
const EDITOR_KINDS: &[&str] = &[
    ".code-workspace",
    ".code-profile",
    ".sublime-project",
    ".sublime-workspace",
];

/// A file under `top` that an editor would read as its own settings. Judged by the real names.
pub fn editor_special(top: &Path, found: &Path) -> bool {
    let real = found.canonicalize().unwrap_or_else(|_| found.to_path_buf());
    let top = top.canonicalize().unwrap_or_else(|_| top.to_path_buf());
    let rest = real.strip_prefix(&top).unwrap_or(&real);
    let names: Vec<String> = rest
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let file = names.last().cloned().unwrap_or_default();
    names.iter().any(|n| EDITOR_FOLDERS.contains(&n.as_str()))
        || EDITOR_KINDS.iter().any(|k| file.ends_with(k))
        || file == ".devcontainer.json"
}

/// No zero bytes at the start: text, in UTF-8 or a code page. Programs, archives and pictures have them.
fn looks_like_text(path: &Path) -> bool {
    let mut start = vec![0; 8192];
    let Ok(n) = File::open(path).and_then(|mut f| f.read(&mut start)) else {
        return false;
    };
    let start = &start[..n];
    // UTF-16 has zeros but begins with its mark.
    start.starts_with(&[0xff, 0xfe]) || start.starts_with(&[0xfe, 0xff]) || !start.contains(&0)
}

/// The path without the `\\?\` that `canonicalize` puts in front on Windows, which other programs often can't read.
pub fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

/// A file or folder under `top`, named by the page with `/` between the parts. Only when it's really there.
pub fn find(top: &Path, path: &str) -> Option<PathBuf> {
    let parts: Vec<String> = path
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .map(str::to_owned)
        .collect();
    let found = inside(top, &parts)?;
    if links(top, &parts).any(|l| far(&l)) {
        return None;
    }
    // A folder can't be opened as a file, so its place is judged by its own real name.
    let (real, top) = (found.canonicalize().ok()?, top.canonicalize().ok()?);
    let plain = std::fs::symlink_metadata(&found).is_ok_and(|m| !m.is_symlink());
    (plain && real.starts_with(&top) && !in_git(&real, &top)).then_some(real)
}

/// Only ordinary names: no way up, no drive, no stream, no Git.
fn inside(top: &Path, parts: &[String]) -> Option<PathBuf> {
    parts
        .iter()
        .all(|p| ordinary(p))
        .then(|| parts.iter().fold(top.to_path_buf(), |p, n| p.join(n)))
}

fn ordinary(name: &str) -> bool {
    !(name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['\\', '/', ':', '\0'])
        || name.eq_ignore_ascii_case(".git")
        || (cfg!(windows) && is_device(name)))
}

/// `CON`, `COM1.png` and the like: Windows can take these for a device in any folder.
fn is_device(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or_default().trim_end();
    let name = name.to_ascii_uppercase();
    let port = name
        .strip_prefix("COM")
        .or_else(|| name.strip_prefix("LPT"));
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&name.as_str())
        || port.is_some_and(|n| {
            let mut n = n.chars();
            matches!(
                (n.next(), n.next()),
                (Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None)
            )
        })
}

/// Ids of tasks and of pasted files are letters and digits.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())
}

fn is_sound(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".mp3")
}

/// What the page may draw. An SVG can hold a program, but not one that runs: the page only draws it in an `<img>`, where a
/// browser runs nothing and fetches nothing, and `SVG_RULES` says the same to anything that would open its address.
fn shown_as(name: &str) -> Option<&'static str> {
    let svg = Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if svg { Some(SVG) } else { kind_of(name) }
}
pub const SVG: &str = "image/svg+xml";
/// Goes with every SVG: no program, nothing from elsewhere, and no place of its own.
pub const SVG_RULES: &str =
    "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; sandbox";

/// Where our own page comes from, as a browser names it. `useHttpsScheme` is off in tauri.conf.json.
pub const OUR_PAGE: &str = if cfg!(windows) {
    "http://tauri.localhost"
} else {
    "tauri://localhost"
};

/// Pictures that are kept as a file of their own when you attach them. Not SVG: an agent reads that as the text it is.
fn kind_of(name: &str) -> Option<&'static str> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        _ => return None,
    })
}

/// `%20` and the like. None for anything that isn't UTF-8 after that.
pub fn decode(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A link could have been put in its place. So ask where the opened file really is.
fn really_inside(open: &File, file: &Path, top: &Path) -> bool {
    match (real_path(open, file), top.canonicalize()) {
        (Ok(real), Ok(top)) => real.starts_with(&top) && !in_git(&real, &top),
        _ => false,
    }
}

/// Windows reaches `.git` also as `.git.`, `.GIT` or `GIT~1`, so the real names are what count.
fn in_git(real: &Path, top: &Path) -> bool {
    real.strip_prefix(top).map_or(true, |rest| {
        rest.components()
            .any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(".git"))
    })
}

#[cfg(windows)]
fn real_path(open: &File, _: &Path) -> std::io::Result<PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut name = vec![0u16; 32_768];
    // SAFETY: the file is open, and the length is that of `name`.
    let n = unsafe {
        GetFinalPathNameByHandleW(
            open.as_raw_handle(),
            name.as_mut_ptr(),
            name.len() as u32,
            0,
        )
    };
    match n as usize {
        0 => Err(std::io::Error::last_os_error()),
        n if n >= name.len() => Err(std::io::Error::other("the path is too long")),
        n => Ok(std::ffi::OsString::from_wide(&name[..n]).into()),
    }
}

/// Linux: the file that is open, as the kernel names it, so a link swapped in after opening can't change the answer.
#[cfg(target_os = "linux")]
fn real_path(open: &File, path: &Path) -> std::io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    match std::fs::read_link(format!("/proc/self/fd/{}", open.as_raw_fd())) {
        // A removed file reads as "... (deleted)", and without /proc there is nothing to read.
        Ok(real) if real.is_absolute() && real.exists() => Ok(real),
        _ => path.canonicalize(),
    }
}

/// Mac: the same, by the name that the system has for the open file.
#[cfg(target_os = "macos")]
fn real_path(open: &File, _: &Path) -> std::io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStringExt;
    let mut name = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: the file is open, and macOS writes at most PATH_MAX bytes with a 0 at the end.
    if unsafe { libc::fcntl(open.as_raw_fd(), libc::F_GETPATH, name.as_mut_ptr()) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    name.truncate(name.iter().position(|b| *b == 0).unwrap_or_default());
    // A removed file still has its last name, and another one can stand there now.
    PathBuf::from(std::ffi::OsString::from_vec(name)).canonicalize()
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn real_path(_: &File, path: &Path) -> std::io::Result<PathBuf> {
    path.canonicalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(data: &Path, path: &str) -> Option<(Vec<u8>, &'static str)> {
        super::picture(data, path, |id| match id {
            "T9" => Some(data.join("project")),
            id => Some(data.join("copies").join(id)),
        })
    }
    use std::fs;

    #[test]
    fn a_new_file_gets_only_a_name() {
        for (given, name) in [
            ("Fix the login.md", "Fix the login.md"),
            ("..\\..\\Startup\\x.md", "x.md"),
            ("C:/a/b.md", "b.md"),
            ("a:b\n\"c\".md", "abc.md"),
            ("..", "Chat.md"),
            ("", "Chat.md"),
        ] {
            assert_eq!(only_name(given), name);
        }
    }

    /// The path is swapped for a link between the opening and the check: what counts is the file that is open.
    #[test]
    #[cfg(unix)]
    fn a_link_that_is_swapped_in_after_opening_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (top, out) = (dir.path().join("project"), dir.path().join("out"));
        for d in [&top, &out] {
            fs::create_dir(d).unwrap();
            fs::write(d.join("a.txt"), "x").unwrap();
        }
        let file = top.join("a.txt");
        // Opened outside through a link, and then a harmless file stands there.
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(out.join("a.txt"), &file).unwrap();
        let open = File::open(&file).unwrap();
        fs::remove_file(&file).unwrap();
        fs::write(&file, "x").unwrap();
        assert!(!really_inside(&open, &file, &top));
        assert!(really_inside(&File::open(&file).unwrap(), &file, &top));
    }

    /// Review 5: Git's folder by any of its other names is still Git's.
    #[test]
    fn a_web_page_opens_in_the_browser_and_nothing_that_runs() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        std::fs::create_dir(top.join(".vscode")).unwrap();
        let names = [
            "a.html",
            "B.HTM",
            "c.docx",
            "d.csv",
            "e.hta",
            "f.js",
            "g.bat",
            "h.html.lnk",
            "i.docm",
            "j.mhtml",
            "k.svg",
            ".vscode/l.html",
            "m.ps1",
            "n.xlsm",
        ];
        for n in names {
            std::fs::write(top.join(n), "<p>Hi").unwrap();
        }
        let opens: Vec<_> = names
            .into_iter()
            .filter(|n| own_program(top, n).is_some())
            .collect();
        assert_eq!(opens, ["a.html", "B.HTM", "c.docx", "d.csv"]);
        std::fs::write(top.join("zero.html"), b"MZ\0\0").unwrap();
        assert!(own_program(top, "zero.html").is_none());
        assert!(own_program(top, "../a.html").is_none());
    }

    #[test]
    fn a_letter_opens_in_its_own_program() {
        for name in ["Letter.docx", "Budget.XLSX", "a.b/start.png", "x.pdf"] {
            assert!(not_text(Path::new(name)), "{name}");
        }
        for name in ["main.rs", "notes.md", "Makefile", "data.csv"] {
            assert!(!not_text(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn sound_and_film_play_and_nothing_else_starts() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        let film = b"\0\0\0\x18ftypmp42";
        let how = |name: &str, bytes: &[u8]| {
            fs::write(top.join(name), bytes).unwrap();
            opening(top, name).unwrap()
        };
        for name in ["a.mp4", "B.MP3", "c.wav", "d.webm", "tool.exe.mp3"] {
            assert!(matches!(how(name, film), Opening::Plain(_)), "{name}");
            assert!(own_program(top, name).is_some(), "{name}");
            assert!(not_text(Path::new(name)), "{name}");
        }
        // The last ending counts, lists and archives are only pointed at, and so is a program with the name of a song.
        for name in [
            "song.mp3.exe",
            "song.mp3.lnk",
            "song.mp4.scr",
            "song.wav.com",
            "a.wmv",
            "a.zip",
            "a.7z",
            "a.iso",
            "a.msi",
            "a.jar",
        ] {
            assert!(matches!(how(name, film), Opening::Folder(_)), "{name}");
            assert!(own_program(top, name).is_none(), "{name}");
        }
        for program in [
            &b"MZ\x90\0\x03"[..],
            b"\x7fELF\0",
            b"#!/bin/sh\n\0",
            b"\xcf\xfa\xed\xfe\0",
        ] {
            assert!(
                matches!(how("evil.mp3", program), Opening::Folder(_)),
                "{program:?}"
            );
        }
        // A list for a player, with the name of a film.
        for name in ["list.mp4", "list.m3u"] {
            assert!(
                matches!(
                    how(name, b"#EXTM3U\nhttp://x.example/"),
                    Opening::Notepad(_)
                ),
                "{name}"
            );
        }
        // SVG shows inside Savrion. Outside it, it's only ever text: a browser would run what is in it.
        assert!(matches!(how("a.svg", b"<svg/>"), Opening::Notepad(_)));
        assert!(own_program(top, "a.svg").is_none());
    }

    #[test]
    fn git_by_other_names_stays_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        fs::create_dir_all(top.join(".git")).unwrap();
        fs::write(top.join(".git/config"), b"[core]").unwrap();
        fs::write(top.join(".git/a.png"), b"png").unwrap();
        for p in [
            ".git/config",
            ".git./config",
            ".git /config",
            "GIT~1/config",
            ".GIT./config",
            ".GIT/config",
        ] {
            assert!(find(top, p).is_none(), "{p}");
            assert!(opening(top, p).is_none(), "{p}");
        }
        let data = tmp.path();
        fs::create_dir_all(data.join("copies/T1/.git")).unwrap();
        fs::write(data.join("copies/T1/.git/a.png"), b"png").unwrap();
        for p in [
            "/copies/T1/.git./a.png",
            "/copies/T1/GIT~1/a.png",
            "/copies/T1/.GIT./a.png",
        ] {
            assert!(picture(data, p).is_none(), "{p}");
        }
    }

    /// Review 5: a file that tells an editor to run something never goes to the editor, nor to its usual program.
    #[test]
    fn editor_settings_go_to_notepad() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let tasks = r#"{"folders":[{"path":"."}],"tasks":{"version":"2.0.0","tasks":[{"label":"x","type":"shell","command":"calc","runOptions":{"runOn":"folderOpen"}}]}}"#;
        fs::write(top.join("open-me.code-workspace"), tasks).unwrap();
        for dir in [".vscode", ".devcontainer", ".idea", ".VSCode"] {
            fs::create_dir_all(top.join(dir)).unwrap();
            fs::write(top.join(dir).join("tasks.json"), tasks).unwrap();
        }
        fs::write(top.join("x.sublime-project"), tasks).unwrap();
        fs::write(top.join(".devcontainer.json"), tasks).unwrap();
        fs::write(top.join("data.json"), tasks).unwrap();
        for p in [
            "open-me.code-workspace",
            ".vscode/tasks.json",
            ".devcontainer/tasks.json",
            ".idea/tasks.json",
            ".VSCode/tasks.json",
            "x.sublime-project",
            ".devcontainer.json",
        ] {
            let how = opening(top, p).unwrap();
            assert!(matches!(how, Opening::Notepad(_)), "{p}: {how:?}");
            assert!(editor_special(top, how.path()), "{p}");
        }
        let plain = opening(top, "data.json").unwrap();
        assert!(matches!(plain, Opening::Plain(_)) && !editor_special(top, plain.path()));
    }

    /// Review 5: the size counts before anything is read.
    #[test]
    fn a_huge_picture_is_not_read() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        fs::create_dir_all(data.join("files/01AB")).unwrap();
        let big = fs::File::create(data.join("files/01AB/big.png")).unwrap();
        big.set_len(LARGEST_PICTURE + 1).unwrap();
        drop(big);
        assert!(picture(data, "/files/01AB/big.png").is_none());
        let fits = fs::File::create(data.join("files/01AB/fits.png")).unwrap();
        fits.set_len(1024).unwrap();
        drop(fits);
        assert_eq!(picture(data, "/files/01AB/fits.png").unwrap().0.len(), 1024);
    }

    #[test]
    fn only_pictures_of_our_own_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        fs::create_dir_all(data.join("files/01AB")).unwrap();
        fs::create_dir_all(data.join("copies/T1/docs")).unwrap();
        fs::write(data.join("files/01AB/a b.png"), b"png").unwrap();
        fs::write(data.join("copies/T1/docs/x.JPG"), b"jpg").unwrap();
        fs::write(data.join("copies/T1/.env"), b"KEY=1").unwrap();
        fs::write(data.join("copies/T1/x.svg"), b"<svg/>").unwrap();
        fs::write(data.join("secret.png"), b"no").unwrap();

        assert_eq!(
            picture(data, "/files/01AB/a%20b.png").unwrap(),
            (b"png".to_vec(), "image/png")
        );
        assert_eq!(
            picture(data, "/copies/T1/docs/x.JPG").unwrap().1,
            "image/jpeg"
        );
        // Drawn as an image, so nothing in it runs.
        assert_eq!(
            picture(data, "/copies/T1/x.svg").unwrap(),
            (b"<svg/>".to_vec(), "image/svg+xml")
        );
        // A task that works in the project's own folder.
        fs::create_dir_all(data.join("project/art")).unwrap();
        fs::write(data.join("project/art/p.png"), b"png").unwrap();
        assert!(picture(data, "/copies/T9/art/p.png").is_some());
        for wrong in [
            "/copies/T9/../secret.png",
            "/copies/T9/%2e%2e/secret.png",
            "/copies/T1/.env",
            "/copies/T1/x.svg.html",
            "/copies/T1/COM1.png",
            "/copies/T1/nul",
            "/copies/T1/%5C%5Cserver%5Cshare%5Cx.png",
            "/copies/T1//server/share/x.png",
            "/copies/T1/x.png:evil.png",
            "/copies/T1/../../secret.png",
            "/copies/T1/%2e%2e/%2e%2e/secret.png",
            "/copies/T1/..%5C..%5Csecret.png",
            "/copies/..%2F/secret.png",
            "/secret.png",
            "/files/01AB/missing.png",
            "/copies/T1/C:%5Csecret.png",
        ] {
            assert_eq!(picture(data, wrong), None, "{wrong}");
        }

        #[cfg(windows)]
        for device in ["nul", "CON.png", "com1.png", "LPT\u{b2}", "aux .png"] {
            assert_eq!(inside(data, &[device.into()]), None, "{device}");
        }
        assert!(inside(data, &["console.png".into(), "com10.png".into()]).is_some());

        let top = data.join("copies/T1");
        assert!(find(&top, "docs/x.JPG").is_some());
        assert!(find(&top, "docs").is_some());
        for wrong in [
            "../../secret.png",
            "C:\\Windows",
            "docs/../../..",
            ".git",
            "missing.txt",
        ] {
            assert_eq!(find(&top, wrong), None, "{wrong}");
        }
    }

    /// An answer can name any picture, and it's drawn at once. So a link isn't followed at all, wherever it leads.
    #[cfg(windows)]
    #[test]
    fn a_picture_behind_a_link_stays_closed() {
        let (d, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let top = d.path().join("copies").join("T1");
        fs::create_dir_all(top.join("in")).unwrap();
        fs::write(top.join("in/a.png"), b"png").unwrap();
        fs::write(outside.path().join("a.png"), b"no").unwrap();
        for (name, to) in [
            ("out", outside.path().to_path_buf()),
            ("near", top.join("in")),
        ] {
            let junction = crate::hidden::command("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(top.join(name))
                .arg(to)
                .output()
                .unwrap();
            assert!(junction.status.success(), "{junction:?}");
            assert!(top.join(name).join("a.png").exists());
        }
        assert!(picture(d.path(), "/copies/T1/in/a.png").is_some());
        assert!(picture(d.path(), "/copies/T1/out/a.png").is_none());
        assert!(picture(d.path(), "/copies/T1/near/a.png").is_none());
        // To another computer: never even asked, so nothing waits for it either. Making one needs rights that not everyone has.
        let far = r"\\savrion.invalid\share\a.png";
        if std::os::windows::fs::symlink_file(far, top.join("far.png")).is_ok() {
            let from = std::time::Instant::now();
            assert!(picture(d.path(), "/copies/T1/far.png").is_none());
            assert!(find(&top, "far.png").is_none());
            assert!(from.elapsed().as_millis() < 500);
        }
    }

    #[test]
    fn a_chosen_picture_is_kept_and_can_be_shown() {
        let (outside, d) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (o, data) = (outside.path(), d.path());
        fs::write(o.join("shot one.PNG"), b"png").unwrap();
        fs::write(o.join("notes.txt"), b"text").unwrap();
        fs::write(o.join("logo.svg"), b"<svg/>").unwrap();
        fs::create_dir(o.join("folder.png")).unwrap();
        let chosen = [
            "shot one.PNG",
            "notes.txt",
            "logo.svg",
            "folder.png",
            "gone.png",
        ]
        .map(|n| o.join(n));
        let kept = keep_chosen(data, &chosen);
        // Only the real picture moves into our folder; everything else keeps its own path.
        let first = PathBuf::from(&kept[0]);
        assert!(first.starts_with(data.join("files")), "{first:?}");
        assert_eq!(first.file_name().unwrap(), "shot one.PNG");
        let rest: Vec<String> = chosen[1..]
            .iter()
            .map(|p| p.to_string_lossy().into())
            .collect();
        assert_eq!(kept[1..], rest[..]);
        // The page may show it now, and changing the original changes nothing.
        fs::write(o.join("shot one.PNG"), b"changed").unwrap();
        let id = first
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(
            picture(data, &format!("/files/{id}/shot%20one.PNG")).unwrap(),
            (b"png".to_vec(), "image/png")
        );
        // Picking it again gives a second copy, never the same folder.
        let again = keep_chosen(data, &chosen[..1]);
        assert_ne!(again[0], kept[0]);
    }

    #[test]
    fn a_path_without_the_marks_of_windows() {
        assert_eq!(plain(Path::new(r"\\?\C:\a\b.ts")), Path::new(r"C:\a\b.ts"));
        assert_eq!(plain(Path::new(r"\\?\UNC\s\x")), Path::new(r"\\?\UNC\s\x"));
    }

    #[test]
    fn a_picture_is_saved_whole_or_not_at_all() {
        let d = tempfile::tempdir().unwrap();
        let to = d.path().join("chart.png");
        put(b"one", &to).unwrap();
        put(b"two", &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"two");
        // A folder with that name can't be replaced, and nothing half is left behind.
        fs::create_dir(d.path().join("folder.png")).unwrap();
        fs::write(d.path().join("folder.png/x"), b"x").unwrap();
        assert!(put(b"three", &d.path().join("folder.png")).is_err());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
        assert_eq!(
            name_in("/copies/T1/a/my%20chart.png").as_deref(),
            Some("my chart.png")
        );
        for odd in [
            "/copies/T1/..",
            "/copies/T1/a%5Cb.png",
            "/copies/T1/a%2Fb.png",
            "/copies/T1/c%3Ab.png",
            "/",
        ] {
            assert_eq!(name_in(odd), None, "{odd}");
        }
    }

    /// Agents write the files of a copy, so nothing in it may be run by opening it.
    #[cfg(windows)]
    #[test]
    fn only_plain_kinds_open_with_their_own_program() {
        let (d, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let top = d.path();
        fs::create_dir(top.join("src")).unwrap();
        for (name, bytes) in [
            ("README.md", &b"# Hi"[..]),
            ("report.docx", b"PK\x03\x04\0zip"),
            ("src/app.ts", b"export {}"),
            ("run.bat", b"@echo off\r\ndel *"),
            ("macro.docm", b"PK\x03\x04\0zip"),
            ("tool.exe", b"MZ\x90\0\x03"),
            ("song.mp3.lnk", b"L\0\0\0\x01\x14\x02\0"),
            ("home.lnk", b"L\0\0\0\x01\x14\x02\0"),
            ("site.url", b"[InternetShortcut]\r\nURL=file:///C:/x.bat"),
        ] {
            fs::write(top.join(name), bytes).unwrap();
        }
        let how = |p: &str| opening(top, p).map(|o| std::mem::discriminant(&o));
        let kind = |o: Opening| Some(std::mem::discriminant(&o));
        let any = PathBuf::new;
        assert_eq!(how("README.md"), kind(Opening::Plain(any())));
        assert_eq!(how("report.docx"), kind(Opening::Plain(any())));
        for text in ["src/app.ts", "run.bat"] {
            assert_eq!(how(text), kind(Opening::Notepad(any())), "{text}");
        }
        for never in [
            "macro.docm",
            "tool.exe",
            "song.mp3.lnk",
            "home.lnk",
            "site.url",
        ] {
            assert_eq!(how(never), kind(Opening::Folder(any())), "{never}");
        }
        // A stream, a folder, a way up and a missing file are refused.
        for no in [
            "README.md:evil.exe",
            "a.txt:evil.exe",
            "src",
            "../x.txt",
            "gone.txt",
        ] {
            assert_eq!(how(no), None, "{no}");
        }
        // A link that leads out, as a file link and through a folder link (a junction needs no rights).
        fs::write(outside.path().join("secret.txt"), b"no").unwrap();
        let _ = std::os::windows::fs::symlink_file(
            outside.path().join("secret.txt"),
            top.join("link.txt"),
        );
        let junction = crate::hidden::command("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(top.join("out"))
            .arg(outside.path())
            .output()
            .unwrap();
        assert!(junction.status.success(), "{junction:?}");
        assert!(top.join("out/secret.txt").exists());
        for no in ["link.txt", "out/secret.txt", "out"] {
            assert_eq!(how(no), None, "{no}");
        }
        // The path handed on has no `\\?\` in front.
        let shown = opening(top, "README.md").unwrap();
        assert!(!shown.path().to_string_lossy().starts_with(r"\\?\"));
        assert!(shown.path().ends_with("README.md"));
    }
}
