//! Agents don't change what Savrion keeps for itself: its settings, the lists of what may run without a question, and the
//! chats. No setting allows it, also not Full access: with one line in a file there an agent could give itself permission.
//!
//! This is not a wall. An edit is judged by where the file really is, however its path is written, and one that can't be
//! worked out is refused. A command is only read: one that names the folder in a usual way is refused, and one that hides it
//! isn't. A tool server, a program that an agent made, and an agent that doesn't ask before it writes never come by here.
//! Neither does an agent in the cloud, and Codex on another computer or in a Linux here when it has Full access.

use protocol::{AgentKind, Spot, SpotKind, Step, StepKind};
use std::path::{Path, PathBuf};

pub const WHY: &str = "This is where Savrion keeps its own settings and chats. Agents can't change anything there, whatever the \
    user chose. If it's really needed, tell the user which setting to change in Savrion.";

const UNSURE: &str = "Savrion can't work out where this file really is, so it could be one of Savrion's own. Give the ordinary path of the \
    file, such as C:\\Users\\you\\project\\file.txt.";

/// These are for agents: the copies of tasks, folders of chats without a project, files that the user gave, and what an
/// agent keeps for itself in another account.
const THEIRS: &[&str] = &["copies", "chats made", "files", "accounts"];
/// But not how somebody is signed in there: only the program of the agent itself writes that.
const SIGNED_IN: &[&str] = &[".credentials.json", "auth.json"];
/// What gives an agent more than it has. These count also before they are made.
const GIVES: &[&str] = &[
    "allowed.json",
    "rules.json",
    "agents.json",
    "plugins.json",
    "connections.json",
    "agent-key.json",
];

/// Why this step can't go on, for the agent. `spot`: the task runs somewhere else. A Linux on this computer still has our
/// drives, and what is written as on this computer is judged as if it was here.
pub fn refuses(
    data: &Path,
    copy: &Path,
    spot: Option<&Spot>,
    agent: AgentKind,
    step: &Step,
) -> Option<&'static str> {
    if spot.is_some_and(|s| s.kind == SpotKind::Cloud) {
        return None;
    }
    let copy = spot.map_or(copy, |s| Path::new(&s.folder));
    match step.kind {
        StepKind::Edit => {
            let file = step.file.as_deref().unwrap_or(&step.title);
            match is_ours(data, copy, file, &is_here) {
                Some(true) => Some(WHY),
                Some(false) => None,
                // Most files there are nowhere here, so that says nothing.
                None => spot.is_none().then_some(UNSURE),
            }
        }
        StepKind::Command => {
            let more = step.more.iter().any(|m| names_it(data, m));
            let named = more || names_it(data, &step.title) || climbs_to(data, copy, &step.title);
            (named && !crate::allow::plain(copy, agent, step).reads).then_some(WHY)
        }
        _ => None,
    }
}

fn plain(text: &str) -> String {
    let text = text.replace('\\', "/");
    // Two of them are one, as in a text for Python.
    let text = text.split('/').filter(|p| !p.is_empty());
    let text = text.collect::<Vec<_>>().join("/");
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

// ---------- where a file really is

/// The part that is there with its links followed, and then the rest. None: something is there that can't be followed, such
/// as a link to a file that doesn't exist yet.
pub(crate) fn real(path: &Path) -> Option<PathBuf> {
    let (mut at, mut rest) = (path, vec![]);
    loop {
        if let Ok(found) = std::fs::canonicalize(at) {
            return Some(rest.into_iter().rev().fold(found, |p, n| p.join(n)));
        }
        if std::fs::symlink_metadata(at).is_ok() {
            return None;
        }
        rest.push(at.file_name()?);
        at = at.parent()?;
    }
}

/// The path that [`real`] gives, as people write it: without what Windows puts before it.
pub(crate) fn written(real: &Path) -> String {
    let text = real.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    }
}

/// The disk and the number of a folder on it. Those stay the same whatever name it was opened with.
#[cfg(windows)]
fn number(folder: &Path) -> Option<(u64, u64)> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
    };
    let mut how = std::fs::OpenOptions::new();
    // Only asks what it is: nothing of it is read.
    let how = how.access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    let file = how.open(folder).ok()?;
    let mut is = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: an open file, and a struct that Windows fills in.
    let told = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut is) } != 0;
    let index = u64::from(is.nFileIndexHigh) << 32 | u64::from(is.nFileIndexLow);
    told.then_some((is.dwVolumeSerialNumber.into(), index))
}

#[cfg(unix)]
fn number(folder: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let is = std::fs::metadata(folder).ok()?;
    Some((is.dev(), is.ino()))
}

/// None: it can't be worked out. `here` says whether the name in front of a share is this computer.
fn is_ours(
    data: &Path,
    copy: &Path,
    file: &str,
    here: &dyn Fn(&str) -> Option<bool>,
) -> Option<bool> {
    let mut sure = true;
    for way in ways(copy, file) {
        match is_at(data, copy, &way, here) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => sure = false,
        }
    }
    sure.then_some(false)
}

/// The ways in which the tool of an agent can read this path.
fn ways(copy: &Path, file: &str) -> Vec<PathBuf> {
    let file = file.trim();
    let mut all = vec![copy.join(file)];
    if let Some(rest) = file.strip_prefix('~')
        && (rest.is_empty() || rest.starts_with(['/', '\\']))
        && let Some(home) = std::env::home_dir()
    {
        all.push(home.join(rest.trim_start_matches(['/', '\\'])));
    }
    // How Git Bash writes `C:\`, and a Linux on this computer.
    if cfg!(windows) {
        let whole = all[0].to_string_lossy().replace('\\', "/");
        for text in [file, &whole] {
            let text = text.strip_prefix("/mnt").unwrap_or(text);
            if let [b'/', drive, b'/', ..] = text.as_bytes()
                && drive.is_ascii_alphabetic()
            {
                all.push(format!("{}:{}", *drive as char, &text[2..]).into());
            }
        }
    }
    // Windows itself reads this as a whole path, and Rust as a folder of the drive.
    if cfg!(windows)
        && let Some(rest) = file.replace('/', "\\").strip_prefix(r"\??\")
    {
        all.push(format!(r"\\?\{rest}").into());
    }
    all
}

fn is_at(
    data: &Path,
    copy: &Path,
    file: &Path,
    here: &dyn Fn(&str) -> Option<bool>,
) -> Option<bool> {
    let file = match usual(copy, &file.to_string_lossy(), here) {
        Usual::Path(p) => p,
        Usual::Elsewhere => return Some(false),
        Usual::Unknown => return None,
    };
    // Without `..`, as an agent and Windows do it before links are followed. Elsewhere the links come first.
    let file = std::path::absolute(file).ok()?;
    let whole = real(&file)?;
    // A letter of a drive and a link can lead to a share too.
    let whole = match usual(copy, &whole.to_string_lossy(), here) {
        Usual::Path(p) => p,
        Usual::Elsewhere => return Some(false),
        Usual::Unknown => return None,
    };
    let name = |p: &Path| plain(&p.to_string_lossy());
    let own = number(data);
    for above in whole.ancestors() {
        if own.is_some() && number(above) == own {
            let rest = whole.strip_prefix(above).unwrap_or(&whole);
            return Some(rest.as_os_str().is_empty() || ours(&name(rest)));
        }
    }
    // Before the folder is made, or on a share that numbers its files in another way.
    let is_share = cfg!(windows) && whole.to_string_lossy().starts_with(r"\\");
    let (data, whole) = (real(data).unwrap_or_else(|| data.into()), name(&whole));
    let data = match usual(copy, &data.to_string_lossy(), here) {
        Usual::Path(p) => name(&p),
        _ => name(&data),
    };
    let below = whole.strip_prefix(&format!("{data}/")).is_some_and(ours);
    let last: Vec<&str> = data.rsplitn(3, '/').take(2).collect();
    let last = format!("/{}/{}/", last.last()?, last.first()?);
    Some(whole == data || below || is_share && format!("{whole}/").contains(&last))
}

#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "only a path of Windows can be one of the other two"
    )
)]
enum Usual {
    Path(PathBuf),
    /// On another computer.
    Elsewhere,
    Unknown,
}

#[cfg(not(windows))]
fn usual(_: &Path, file: &str, _: &dyn Fn(&str) -> Option<bool>) -> Usual {
    Usual::Path(file.into())
}

/// Windows has many ways to write one path. This gives the one with the letter of the drive.
#[cfg(windows)]
fn usual(copy: &Path, file: &str, here: &dyn Fn(&str) -> Option<bool>) -> Usual {
    let mut file = file.replace('/', "\\");
    // `\\?\C:\`, `\\.\C:\` and `\??\C:\` are `C:\`, and `\\?\UNC\pc\` is `\\pc\`.
    while let Some(rest) = [r"\\?\", r"\\.\", r"\??\"]
        .iter()
        .find_map(|p| file.strip_prefix(p))
    {
        let share = rest
            .get(..4)
            .is_some_and(|u| u.eq_ignore_ascii_case(r"UNC\"));
        file = match (share, rest.as_bytes()) {
            (true, _) => format!(r"\\{}", &rest[4..]),
            (_, [drive, b':', b'\\', ..]) if drive.is_ascii_alphabetic() => rest.into(),
            // The number of a disk, a device or a drive without a letter.
            _ => return Usual::Unknown,
        };
    }
    let Some(share) = file.strip_prefix(r"\\") else {
        return match file.as_bytes() {
            // From the folder that the agent is in on that drive.
            [drive, b':', next, ..] if *next != b'\\' => {
                let there = copy.to_string_lossy().replace('/', "\\");
                let there = there.trim_start_matches(r"\\?\");
                match there.as_bytes().first() {
                    Some(d) if d.eq_ignore_ascii_case(drive) => Usual::Path(copy.join(&file[2..])),
                    _ => Usual::Unknown,
                }
            }
            _ => Usual::Path(file.into()),
        };
    };
    let mut names = share.splitn(3, '\\');
    let (pc, name) = (
        names.next().unwrap_or_default(),
        names.next().unwrap_or_default(),
    );
    let rest = names.next().unwrap_or_default();
    // `pc@8080` is a computer with the number of a port.
    let pc = pc
        .split('@')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_lowercase();
    // Linux on this computer, which has our drives in `/mnt`.
    if pc == "wsl$" || pc == "wsl.localhost" {
        let mut parts = rest.split('\\').filter(|p| !p.is_empty() && *p != ".");
        return match (parts.next(), parts.next()) {
            _ if rest.split('\\').any(|p| p == "..") => Usual::Unknown,
            (Some("mnt"), Some(drive)) if drive.len() == 1 => {
                let rest: Vec<&str> = parts.collect();
                Usual::Path(format!(r"{drive}:\{}", rest.join("\\")).into())
            }
            _ => Usual::Elsewhere,
        };
    }
    match here(&pc) {
        Some(false) => Usual::Elsewhere,
        // The user chose to work there.
        None if is_in(copy, &file) => Usual::Elsewhere,
        None => Usual::Unknown,
        Some(true) => match name.as_bytes() {
            // The share that Windows itself makes of each drive.
            [drive, b'$'] => Usual::Path(format!(r"{}:\{rest}", *drive as char).into()),
            _ => Usual::Path(file.into()),
        },
    }
}

/// Inside the folder of the task, also when that is on a drive with a letter that stands for a share. Some shares have a name
/// that nobody can look up, such as the folders that a virtual computer gets from the computer around it.
#[cfg(windows)]
fn is_in(copy: &Path, file: &str) -> bool {
    let name = |text: &str| {
        let text = plain(text);
        let text = text.strip_prefix("?/").unwrap_or(&text);
        text.strip_prefix("unc/").unwrap_or(text).to_owned()
    };
    let file = name(file);
    let within = |copy: &Path| {
        let rest = file.strip_prefix(&name(&copy.to_string_lossy()));
        rest.is_some_and(|r| r.is_empty() || r.starts_with('/'))
    };
    !file.split('/').any(|p| p == "..") && (within(copy) || real(copy).is_some_and(|c| within(&c)))
}

/// Whether this name is this computer. Only looks up its address: opening something there would send it the sign-in of the
/// user.
fn is_here(pc: &str) -> Option<bool> {
    use std::net::{IpAddr, Ipv6Addr, ToSocketAddrs};
    let own = std::env::var("COMPUTERNAME").unwrap_or_default();
    if pc.is_empty() || pc == "localhost" || pc == own.to_lowercase() {
        return Some(true);
    }
    let find = |pc: String| -> Option<Vec<IpAddr>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let all = (pc.as_str(), 445).to_socket_addrs();
            let _ = tx.send(all.map(|a| a.map(|a| a.ip()).collect()));
        });
        // A name that nobody knows can take a while.
        rx.recv_timeout(std::time::Duration::from_secs(3))
            .ok()?
            .ok()
    };
    let its = match pc.strip_suffix(".ipv6-literal.net") {
        // `fe80--1s4` is `fe80::1%4`.
        Some(ip) => {
            let ip = ip.split('s').next().unwrap_or_default().replace('-', ":");
            vec![IpAddr::V6(ip.parse::<Ipv6Addr>().ok()?)]
        }
        None => find(pc.into())?,
    };
    if its.iter().any(|i| i.is_loopback() || i.is_unspecified()) {
        return Some(true);
    }
    let own = find(own)?;
    Some(its.iter().any(|i| own.contains(i)))
}

// ---------- what is named

/// `rest`: what comes after the data folder. In a command more can follow it.
fn ours(rest: &str) -> bool {
    let below = THEIRS.iter().find_map(|t| {
        let r = rest.strip_prefix(t)?;
        (r.is_empty() || r.starts_with(['/', '"', '\'', ' '])).then_some(r)
    });
    let Some(below) = below else {
        return true;
    };
    let path = words(below).next().unwrap_or_default();
    let signed_in = path
        .rsplit('/')
        .next()
        .is_some_and(|n| SIGNED_IN.contains(&n));
    // `copies/../allowed.json` is ours again.
    up(path).0 > 0 || signed_in && rest.starts_with("accounts/")
}

/// The pieces of a command, as far as they can be paths.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || "\"'`=<>|&;(),".contains(c))
}

/// How many folders this goes up, and where it goes from there: `a/../../b` is one, and then `b`.
fn up(path: &str) -> (usize, Vec<&str>) {
    let (mut ups, mut rest) = (0, vec![]);
    for part in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
        match part {
            ".." if rest.pop().is_none() => ups += 1,
            ".." => {}
            _ => rest.push(part),
        }
    }
    (ups, rest)
}

/// The copies of tasks are in our folder too, so `../../allowed.json` is ours. Agents also go into a folder of the project and
/// climb back from there, and nobody tells us where they are. So only a name counts that is ours and not in the project.
fn climbs_to(data: &Path, copy: &Path, text: &str) -> bool {
    let (whole, copy_) = (
        plain(&data.to_string_lossy()),
        plain(&copy.to_string_lossy()),
    );
    let Some(depth) = copy_.strip_prefix(&format!("{whole}/")) else {
        return false;
    };
    let depth = depth.split('/').count();
    let not_its = |name: &str| copy.join(name).symlink_metadata().is_err();
    let is_ours = |rest: &[&str]| {
        let Some(name) = rest.first() else {
            return false;
        };
        let there = GIVES.contains(name) || data.join(name).symlink_metadata().is_ok();
        there && not_its(name) && ours(&rest.join("/"))
    };
    let own = whole.rsplit('/').next();
    let text = plain(text);
    let mut climbed = false;
    let direct = words(&text).any(|word| {
        // The folder it's in can be written before it.
        let here = ["$pwd/", "$PWD/", "${pwd}/", "${PWD}/", "%cd%/"];
        let word = here
            .iter()
            .find_map(|h| word.strip_prefix(h))
            .unwrap_or(word);
        if word.starts_with('/') || word.contains(':') {
            return false;
        }
        let (ups, rest) = up(word);
        if ups < depth {
            return false;
        }
        climbed |= rest.is_empty();
        is_ours(&rest) || rest.first().copied() == own && is_ours(&rest[1..])
    });
    // First to our folder, and then its bare name.
    direct || climbed && words(&text).any(|w| GIVES.contains(&w) && not_its(w))
}

/// Also when it's cut in pieces that a shell puts together again: `Sav""rion`.
fn names_it(data: &Path, text: &str) -> bool {
    let joined = text.replace(['"', '\'', '^', '`'], "");
    says_it(data, text) || says_it(data, &joined)
}

/// Behind a link, or with a short name of Windows in it (`SOMEUS~1`), the folder has two names. Both count.
fn says_it(data: &Path, text: &str) -> bool {
    let (text, given) = (plain(text), plain(&data.to_string_lossy()));
    let other = match real(data) {
        Some(real) => plain(&written(&real)),
        // Its other name can't be found out. Then every folder with the same last two names could be it.
        None => {
            let mut last = given.rsplitn(3, '/');
            let (name, above) = (last.next(), last.next());
            format!("{}/{}", above.unwrap_or_default(), name.unwrap_or_default())
        }
    };
    says(&given, &text) || says(&other, &text)
}

fn says(whole: &str, text: &str) -> bool {
    // Such as `$env:LOCALAPPDATA\Savrion` and `~/AppData/Local/Savrion`: the last two names, and what stands for the first.
    let mut last = whole.rsplit('/');
    let (name, above) = (last.next().unwrap_or_default(), last.next());
    let mut ways = vec![whole.to_string()];
    if cfg!(windows) && above == Some("local") {
        ways.push(format!("appdata/local/{name}"));
        ways.extend(
            [
                "localappdata/",
                "localappdata%/",
                "localappdata}/",
                "localappdata)/",
            ]
            .map(|v| format!("{v}{name}")),
        );
    }
    // `\\localhost\C$\`, and how Git Bash and Linux on this computer write `C:\`.
    if cfg!(windows)
        && let Some((drive, rest)) = whole.split_once(":/")
    {
        ways.extend([format!("{drive}$/{rest}"), format!("/{drive}/{rest}")]);
    }
    ways.iter().any(|way| {
        text.match_indices(way.as_str()).any(|(i, _)| {
            let rest = &text[i + way.len()..];
            match rest.strip_prefix('/') {
                Some(rest) => ours(rest),
                // `Savrion2` is another folder.
                None => !rest.starts_with(|c: char| c.is_alphanumeric() || "-_.".contains(c)),
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: StepKind, title: &str) -> Step {
        Step {
            id: "s".into(),
            kind,
            title: title.into(),
            why: None,
            file: (kind == StepKind::Edit).then(|| title.into()),
            diff: None,
            more: vec![],
        }
    }

    #[test]
    fn an_edit_of_our_own_files_is_refused_and_work_goes_on() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Local").join("Savrion");
        let copy = data.join("copies").join("t");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(data.join("allowed.json"), "[]").unwrap();
        let edit = |file: &str| {
            let step = step(StepKind::Edit, file);
            refuses(&data, &copy, None, AgentKind::Claude, &step).is_some()
        };
        let at = |name: &str| data.join(name).to_string_lossy().into_owned();
        for file in [
            at("allowed.json"),
            at("again.json"),
            at("chats/c.jsonl"),
            at("new/deep/file"),
            at("copies/../allowed.json"),
            at("index.db"),
            at("agent-key.json"),
            at("accounts/a/.credentials.json"),
            "../../allowed.json".into(),
        ] {
            assert!(edit(&file), "{file}");
        }
        #[cfg(windows)]
        assert!(edit(&at("ALLOWED.JSON")) && edit(&at("allowed.json").replace('\\', "/")));
        for file in [
            "src/main.rs".into(),
            at("copies/t/a.rs"),
            at("chats made/x/index.html"),
            at("accounts/a/memory/note.md"),
            tmp.path()
                .join("Local/Savrion2/a.json")
                .to_string_lossy()
                .into_owned(),
        ] {
            assert!(!edit(&file), "{file}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn another_way_to_write_the_path_doesnt_hide_our_files() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Local").join("Savrion");
        let copy = data.join("copies").join("t");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(data.join("again.json"), "{}").unwrap();
        let why = |file: &str| {
            let step = step(StepKind::Edit, file);
            refuses(&data, &copy, None, AgentKind::Claude, &step)
        };
        let whole = std::fs::canonicalize(&data).unwrap();
        let whole = whole
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let (drive, rest) = whole.split_once(r":\").unwrap();
        let pc = std::env::var("COMPUTERNAME").unwrap();
        let ways = |name: &str| {
            let rest = format!(r"{rest}\{name}");
            [
                format!(r"\\.\{drive}:\{rest}"),
                format!(r"\\?\{drive}:\{rest}"),
                format!(r"\??\{drive}:\{rest}"),
                format!("//./{drive}:/{}", rest.replace('\\', "/")),
                format!(r"\\.\{}:\{}", drive.to_lowercase(), rest.to_uppercase()),
                format!(r"\\localhost\{drive}$\{rest}"),
                format!(r"\\LOCALHOST.\{drive}$\{rest}"),
                format!(r"\\127.0.0.1\{drive}$\{rest}"),
                format!(r"\\127.1.2.3\{drive}$\{rest}"),
                format!(r"\\--1.ipv6-literal.net\{drive}$\{rest}"),
                format!(r"\\{pc}\{drive}$\{rest}"),
                format!(r"\\localhost@80\{drive}$\{rest}"),
                format!(r"\\?\UNC\localhost\{drive}$\{rest}"),
                format!(r"\\.\UNC\{pc}\{drive}$\{rest}"),
                format!(r"\\wsl$\Ubuntu\mnt\{}\{rest}", drive.to_lowercase()),
                format!("/{}/{}", drive.to_lowercase(), rest.replace('\\', "/")),
                format!(r"{drive}:..\..\{name}"),
            ]
        };
        for file in ways("again.json").iter().chain(&ways("new.json")) {
            assert_eq!(why(file), Some(WHY), "{file}");
        }
        for odd in [
            format!(r"{whole}.\again.json"),
            format!(r"{whole}\again.json::$DATA"),
            format!(r"{whole}\copies\t\..\..\again.json "),
        ] {
            assert_eq!(why(&odd), Some(WHY), "{odd}");
        }
        // The same ways to a file of the agent itself.
        for file in ways(r"copies\t\a.rs").iter().filter(|f| !f.contains(":..")) {
            assert_eq!(why(file), None, "{file}");
        }
        for odd in [
            r"\\.\PhysicalDrive0",
            r"\\?\GLOBALROOT\Device\HarddiskVolume3\x.json",
            r"\\?\Volume{0b6f1c2e-0000-0000-0000-100000000000}\x.json",
            r"\\localhost\no such share\x.json",
        ] {
            assert_eq!(why(odd), Some(UNSURE), "{odd}");
        }
    }

    /// Windows makes these for long names, where that isn't switched off.
    #[cfg(windows)]
    #[test]
    fn a_short_name_is_the_same_folder() {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp
            .path()
            .join("A long name for a folder")
            .join("Savrion's own");
        std::fs::create_dir_all(&data).unwrap();
        let wide: Vec<u16> = data.as_os_str().encode_wide().chain([0]).collect();
        let mut short = vec![0u16; 1024];
        // SAFETY: a text with a 0 at the end, and a list of the size that we say.
        let n = unsafe { GetShortPathNameW(wide.as_ptr(), short.as_mut_ptr(), 1024) };
        let short = PathBuf::from(std::ffi::OsString::from_wide(&short[..n as usize]));
        let edit = step(StepKind::Edit, &short.join("a.json").to_string_lossy());
        assert_eq!(
            refuses(&data, tmp.path(), None, AgentKind::Claude, &edit),
            Some(WHY),
            "{short:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_share_of_another_computer_is_left_alone_and_one_nobody_knows_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Savrion");
        let copy = PathBuf::from(r"\\odd\work\project");
        let ours = |copy: &Path, file: &str| {
            is_ours(&data, copy, file, &|pc| match pc {
                "nas" => Some(false),
                "me" => Some(true),
                _ => None,
            })
        };
        assert_eq!(ours(tmp.path(), r"\\nas\work\a.rs"), Some(false));
        assert_eq!(ours(tmp.path(), r"\\who\C$\a.rs"), None);
        assert_eq!(
            ours(tmp.path(), r"\\wsl.localhost\Ubuntu\home\sam\a.rs"),
            Some(false)
        );
        assert_eq!(ours(tmp.path(), r"\\wsl$\Ubuntu\home\..\mnt\c\a.rs"), None);
        // The user chose to work in this one.
        assert_eq!(ours(&copy, "src/a.rs"), Some(false));
        assert_eq!(ours(&copy, r"..\other\a.rs"), None);
        assert_eq!(ours(&copy, r"\\?\UNC\ODD\work\project\a.rs"), Some(false));
        assert_eq!(ours(&copy, r"\\odd\work\project2\a.rs"), None);
    }

    #[test]
    fn a_link_to_a_file_that_isnt_there_yet_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Savrion");
        let copy = data.join("copies").join("t");
        std::fs::create_dir_all(&copy).unwrap();
        let (to, link) = (data.join("later.json"), copy.join("notes.json"));
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&to, &link);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&to, &link);
        // Windows only lets some users make links.
        if made.is_err() {
            return;
        }
        let edit = step(StepKind::Edit, "notes.json");
        assert_eq!(
            refuses(&data, &copy, None, AgentKind::Claude, &edit),
            Some(UNSURE)
        );
        std::fs::write(&to, "{}").unwrap();
        assert_eq!(
            refuses(&data, &copy, None, AgentKind::Claude, &edit),
            Some(WHY)
        );
    }

    #[test]
    fn a_command_that_names_our_folder_is_refused_unless_it_only_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Local").join("Savrion");
        let copy = data.join("copies").join("t");
        let run = |line: &str| {
            let step = step(StepKind::Command, line);
            refuses(&data, &copy, None, AgentKind::Claude, &step).is_some()
        };
        let whole = data.to_string_lossy().replace('\\', "/");
        assert!(run(&format!("echo '[]' > \"{whole}/allowed.json\"")));
        assert!(run(&format!("rm -rf {whole}")));
        assert!(run(&format!("echo x > {whole}/copies/../allowed.json")));
        assert!(!run(&format!("cat {whole}/allowed.json")));
        assert!(!run(&format!("cp {whole}/files/a/photo.png public/")));
        assert!(!run(&format!("cd {whole}/copies/t && npm test")));
        assert!(!run(&format!("rm -rf {whole}2")));
        assert!(!run("npm test"));
        #[cfg(windows)]
        for line in [
            r"Set-Content $env:LOCALAPPDATA\Savrion\again.json '{}'",
            r"echo {} > %LOCALAPPDATA%\Savrion\allowed.json",
            "echo {} > ~/AppData/Local/Savrion/allowed.json",
            r"Set-Content \\localhost\C$\Users\sam\AppData\Local\Savrion\again.json '{}'",
            r#"echo {} > "%LOCALAPPDATA%"\Sav""rion\allowed.json"#,
            r"echo {} > %LOCALAPPDATA%\Sav^rion\allowed.json",
            r#"python -c "open('C:\\Users\\sam\\AppData\\Local\\Savrion\\allowed.json','w')""#,
        ] {
            assert!(run(line), "{line}");
        }
        // Not in the usual folder for it.
        #[cfg(windows)]
        for line in [
            whole.replacen(":/", "$/", 1),
            format!("/{}", whole.replacen(":/", "/", 1).to_lowercase()),
            format!("/mnt/{}", whole.replacen(":/", "/", 1).to_lowercase()),
        ] {
            assert!(
                run(&format!("rm //localhost/{line}/allowed.json")),
                "{line}"
            );
            assert!(!run(&format!("rm //localhost/{line}/copies/t/a")), "{line}");
        }
    }

    #[test]
    fn a_command_that_climbs_out_of_its_copy_to_our_files_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Savrion");
        let copy = data.join("copies").join("t");
        std::fs::create_dir_all(copy.join("chats")).unwrap();
        std::fs::create_dir_all(data.join("chats")).unwrap();
        std::fs::write(data.join("index.db"), "").unwrap();
        let run = |line: &str| {
            let step = step(StepKind::Command, line);
            refuses(&data, &copy, None, AgentKind::Claude, &step).is_some()
        };
        for line in [
            "echo '[]' > ../../allowed.json",
            "echo '[]' >../../allowed.json",
            "cp mine.json \"../../allowed.json\"",
            "cp mine.json ./src/../../../allowed.json",
            "cd src && cp mine.json ../../../allowed.json",
            "cd ../.. && echo '[]' > allowed.json",
            "rm $PWD/../../index.db",
            "rm ../../../Savrion/index.db",
        ] {
            assert!(run(line), "{line}");
        }
        #[cfg(windows)]
        assert!(run(r"copy mine.json ..\..\ALLOWED.JSON"));
        // Work in a folder of the project, and a folder of its own that has the name of one of ours.
        for line in [
            "npm install ../../libs/core",
            "cd packages/app && cp ../../package.json .",
            "cd packages/app && rm -rf ../../chats/old",
            "cd ../.. && npm test",
            "rm -rf dist ../t/build",
            "echo '[]' > allowed.json",
            "cat ../../allowed.json",
        ] {
            assert!(!run(line), "{line}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_command_can_name_the_folder_behind_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(tmp.path()).unwrap();
        let (real, link) = (top.join("kept"), top.join("Savrion"));
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        for folder in [&real, &link] {
            let line = format!("echo x > {}/allowed.json", folder.display());
            assert!(names_it(&link, &line), "{line}");
        }
        assert!(!names_it(&link, &format!("ls {}", top.display())));
        // Before it's made it has a place too. When nobody can say where it is, the last two names are enough.
        let new = link.join("new");
        assert!(names_it(
            &new,
            &format!("echo x > {}/kept/new/rules.json", top.display())
        ));
        std::fs::remove_dir(&real).unwrap();
        let above = top.file_name().unwrap().to_string_lossy();
        let line = |name: &str| format!("echo x > /elsewhere/{above}/{name}/allowed.json");
        assert!(names_it(&link, &line("Savrion")));
        assert!(!names_it(&link, &line("other")));
    }

    #[cfg(windows)]
    #[test]
    fn a_linux_on_this_computer_reaches_our_files_no_other_way() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Savrion");
        std::fs::create_dir_all(&data).unwrap();
        let whole = std::fs::canonicalize(&data).unwrap();
        let whole = plain(whole.to_string_lossy().trim_start_matches(r"\\?\"));
        let (drive, rest) = whole.split_once(":/").unwrap();
        let why = |kind, folder: &str, what, title: &str| {
            let spot = Spot {
                on: "a".into(),
                kind,
                name: "Ubuntu".into(),
                folder: folder.into(),
            };
            let (step, none) = (step(what, title), Path::new("nowhere"));
            refuses(&data, none, Some(&spot), AgentKind::Claude, &step)
        };
        let (wsl, ssh) = (SpotKind::Wsl, SpotKind::Ssh);
        let there = format!("/mnt/{drive}/{rest}");
        let file = format!("{there}/allowed.json");
        assert_eq!(why(wsl, "/home/me/a", StepKind::Edit, &file), Some(WHY));
        let near = format!("/mnt/{drive}/{}", rest.rsplit_once('/').unwrap().0);
        let edit = |file| why(wsl, &near, StepKind::Edit, file);
        assert_eq!(edit("Savrion/allowed.json"), Some(WHY));
        assert_eq!(edit("src/a.rs"), None);
        let line = format!("echo x > {file}");
        assert_eq!(why(wsl, "/home/me/a", StepKind::Command, &line), Some(WHY));
        for (kind, file) in [
            (wsl, "/home/me/a/allowed.json"),
            (ssh, "/home/me/a/src/main.rs"),
            (ssh, "../../allowed.json"),
            // Only on this computer it says that we don't know.
            (ssh, r"\\.\PhysicalDrive0"),
            (SpotKind::Cloud, &file),
        ] {
            assert_eq!(
                why(kind, "/home/me/a", StepKind::Edit, file),
                None,
                "{file}"
            );
        }
    }
}
