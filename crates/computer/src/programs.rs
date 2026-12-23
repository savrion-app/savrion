//! Where the programs of this computer are. Windows gives a program the PATH of the moment it starts, and the engine can
//! run for weeks. So before we look for a program, and before we start one that looks itself, [`refresh`] adds what was
//! installed since then. A Mac and Linux give a program from the Dock or a menu only a short PATH: see `login.rs`.
//!
//! Nothing is ever started from a folder where an agent can write: not from the current folder, not through a place in
//! PATH that isn't whole, and not from the folder of a project or a copy ([`keep_out`]).

#[cfg(windows)]
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The folders of projects and copies.
static OUT: Mutex<Vec<Out>> = Mutex::new(Vec::new());

struct Out {
    path: PathBuf,
    /// Which folder it is, whatever its name. Most disks of a Mac take `Project` and `project` for the same folder.
    #[cfg(unix)]
    id: Option<Id>,
}

impl Out {
    fn of(path: PathBuf) -> Out {
        Out {
            #[cfg(unix)]
            id: id(&path),
            path,
        }
    }

    fn has(&self, all: &Ways) -> bool {
        #[cfg(unix)]
        if self.id.is_some_and(|id| all.ids.iter().any(|other| same(&id, other))) {
            return true;
        }
        all.paths.iter().any(|p| inside(p, &self.path))
    }
}

/// All that tells where a file is: how it's named, where that really leads, and the number of every folder above it.
struct Ways {
    paths: [PathBuf; 2],
    #[cfg(unix)]
    ids: Vec<Id>,
}

impl Ways {
    fn of(path: &Path) -> Ways {
        let paths = [plain(path), real(path)];
        Ways {
            #[cfg(unix)]
            ids: paths.iter().flat_map(|p| p.ancestors()).filter_map(id).collect(),
            paths,
        }
    }
}

/// The disk, the number there and when it was made. Linux gives the number of a folder that is gone to a new one, and that
/// one has nothing to do with the project. A Mac doesn't, and a network disk there can say another time later.
#[cfg(unix)]
type Id = (u64, u64, Option<std::time::SystemTime>);

#[cfg(unix)]
fn id(path: &Path) -> Option<Id> {
    use std::os::unix::fs::MetadataExt;
    let made = |m: &std::fs::Metadata| m.created().ok().filter(|_| cfg!(target_os = "linux"));
    path.metadata().ok().map(|m| (m.dev(), m.ino(), made(&m)))
}

/// Not every disk says when a folder was made. In doubt the number counts, so the project stays kept out.
#[cfg(unix)]
fn same(a: &Id, b: &Id) -> bool {
    (a.0, a.1) == (b.0, b.1) && (a.2.is_none() || b.2.is_none() || a.2 == b.2)
}

/// From now on no program is found in this folder, also not through a link. A project that is the whole home folder of the
/// user (or a whole disk) doesn't count: every program of the user is in there.
pub fn keep_out(folder: &Path) {
    let new = Out::of(real(folder));
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    if home.is_some_and(|home| new.has(&Ways::of(Path::new(&home)))) {
        return;
    }
    let mut out = OUT.lock().unwrap_or_else(PoisonError::into_inner);
    // One that was made again has another number.
    out.retain(|o| o.path != new.path);
    out.push(new);
}

/// How many folders are kept out. Goes up with each new one.
#[cfg(unix)]
pub(crate) fn kept_out() -> usize {
    OUT.lock().unwrap_or_else(PoisonError::into_inner).len()
}

/// If a program here may be started: the whole path is known, and it's in no folder of a project or a copy.
pub fn allowed(program: &Path) -> bool {
    if !program.is_absolute() {
        return false;
    }
    let at = Ways::of(program);
    let out = OUT.lock().unwrap_or_else(PoisonError::into_inner);
    !out.iter().any(|folder| folder.has(&at))
}

/// The real path, as far as it exists.
fn real(path: &Path) -> PathBuf {
    let mut rest = vec![];
    let mut at = path;
    loop {
        if let Ok(real) = std::fs::canonicalize(at) {
            return plain(&rest.iter().rev().fold(real, |p, name| p.join(name)));
        }
        match (at.parent(), at.file_name()) {
            (Some(up), Some(name)) => {
                rest.push(name.to_os_string());
                at = up;
            }
            _ => return plain(path),
        }
    }
}

/// Without the `\\?\` that Windows puts in front, and without `..`.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let path = match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => PathBuf::from(format!(r"\\{rest}")),
        None => text.strip_prefix(r"\\?\").map_or(path.into(), PathBuf::from),
    };
    std::path::absolute(&path).unwrap_or(path)
}

/// If the disk of this folder takes `Name` and `name` for the same file. Windows does, most Macs do, and Linux doesn't.
pub fn ignores_case(folder: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(name) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return false };
        // SAFETY: the name ends with a zero. It says 1 where capitals count, and -1 when it can't say.
        unsafe { libc::pathconf(name.as_ptr(), libc::_PC_CASE_SENSITIVE) == 0 }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = folder;
        cfg!(windows)
    }
}

fn inside(path: &Path, folder: &Path) -> bool {
    if !cfg!(windows) {
        return path.starts_with(folder);
    }
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    low(path).starts_with(low(folder))
}

/// Every whole folder in PATH. On a Mac and Linux also what a terminal of the user has in it.
pub fn folders() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let ours: Vec<PathBuf> = std::env::split_paths(&path).filter(|f| f.is_absolute()).collect();
    #[cfg(unix)]
    if let Some(all) = crate::login::folders(&ours) {
        return all;
    }
    ours
}

/// The first `name` (with its `.exe`) in PATH, and then in `more`.
pub fn find(name: &str, more: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    folders().into_iter().chain(more).map(|f| f.join(name)).find(|p| runs(p) && allowed(p))
}

/// A file that can be started. Windows looks at its name for that, a Mac and Linux at a mark on the file.
pub fn runs(file: &Path) -> bool {
    #[cfg(unix)]
    let marked = |m: &std::fs::Metadata| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let marked = |_: &std::fs::Metadata| true;
    file.metadata().is_ok_and(|m| m.is_file() && marked(&m))
}

/// Gives a program that we start the PATH that it would have in a terminal of the user. Windows does that itself, with
/// [`refresh`]. Also the folder of the program when Node lies in it: a program of npm is a script that looks for it. And a
/// language, because from the Dock there is none, and then many programs break letters with accents.
pub fn equip(c: &mut std::process::Command) {
    #[cfg(unix)]
    {
        let set = |name: &&str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        if !["LC_ALL", "LC_CTYPE", "LANG"].iter().any(set) {
            c.env("LANG", if cfg!(target_os = "macos") { "en_US.UTF-8" } else { "C.UTF-8" });
        }
        let ours = std::env::var_os("PATH").unwrap_or_default();
        let ours: Vec<PathBuf> = std::env::split_paths(&ours).collect();
        let Some(mut all) = crate::login::folders(&ours) else { return };
        let its = Path::new(c.get_program()).parent().filter(|f| f.is_absolute() && runs(&f.join("node")));
        if let Some(its) = its.filter(|f| !all.iter().any(|a| a == f) && allowed(&f.join("node"))) {
            all.push(its.into());
        }
        if let Ok(path) = std::env::join_paths(all) {
            c.env("PATH", path);
        }
    }
    #[cfg(not(unix))]
    let _ = c;
}

/// From now on the shell of the user is asked where programs are, as soon as somebody needs one: see [`refresh`] and
/// [`settle`]. Windows needs none of this.
pub fn begin() {
    #[cfg(unix)]
    crate::login::begin();
}

/// Waits a few seconds at most for a shell that is asked now. Not where a window waits for us.
pub fn settle() {
    #[cfg(unix)]
    crate::login::settle();
}

/// The shell of the user hasn't said yet where programs are, so one that isn't found can still be there. Never on Windows.
pub fn unsure() -> bool {
    #[cfg(unix)]
    return crate::login::unsure();
    #[cfg(not(unix))]
    false
}

/// Goes up when the shell said something new. Then it's worth looking for programs again.
pub fn turn() -> u32 {
    #[cfg(unix)]
    return crate::login::turn();
    #[cfg(not(unix))]
    0
}

/// Where version managers of Node and such put commands, for one who doesn't have those in PATH.
pub fn managed(home: &Path) -> Vec<PathBuf> {
    #[cfg(unix)]
    return crate::login::managed(home);
    #[cfg(not(unix))]
    {
        let _ = home;
        vec![]
    }
}

/// The shell that the user chose for their terminals.
#[cfg(unix)]
pub fn shell() -> Option<PathBuf> {
    crate::login::shell()
}

/// /usr/bin/git can start Apple's developer tools installer even for "git version".
/// Inspect candidates without spawning git, xcrun or a shell. Include common
/// locations because an app started from Finder can have a very short PATH.
#[cfg(target_os = "macos")]
pub fn git() -> Option<PathBuf> {
    // Git is looked for while the window opens, so that alone doesn't ask the shell for the first time.
    crate::login::again();
    git_now().or_else(|| {
        settle();
        git_now()
    })
}

#[cfg(target_os = "macos")]
fn git_now() -> Option<PathBuf> {
    let extra = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/Library/Developer/CommandLineTools/usr/bin",
        "/Applications/Xcode.app/Contents/Developer/usr/bin",
    ];
    mac_git(folders().into_iter().chain(extra.map(PathBuf::from)), Path::new("/usr/bin/git"))
}

#[cfg(all(unix, any(test, target_os = "macos")))]
fn mac_git(folders: impl IntoIterator<Item = PathBuf>, shim: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;

    // File identity also catches symlinks, hard links and case variants.
    let identity = |m: &std::fs::Metadata| (m.dev(), m.ino());
    let installer = match shim.metadata() {
        Ok(meta) => Some(identity(&meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    folders.into_iter().find_map(|dir| {
        let candidate = dir.join("git");
        if candidate == shim || !candidate.is_absolute() {
            return None;
        }
        let path = candidate.canonicalize().ok()?;
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.mode() & 0o111 == 0 || Some(identity(&meta)) == installer {
            return None;
        }
        (allowed(&candidate) && allowed(&path)).then_some(path)
    })
}

#[cfg(not(target_os = "macos"))]
/// Git, also when it was installed for one user, with Scoop, or while we ran.
pub fn git() -> Option<PathBuf> {
    // It's looked for while the window opens, so that alone doesn't ask the shell for the first time.
    #[cfg(unix)]
    crate::login::again();
    #[cfg(not(unix))]
    refresh();
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let at = |base: &str, rest: &str| var(base).map(|b| b.join(rest));
    let mut more: Vec<Option<PathBuf>> = if cfg!(windows) {
        vec![
            at("ProgramFiles", r"Git\cmd"),
            at("LOCALAPPDATA", r"Programs\Git\cmd"),
            at("USERPROFILE", r"scoop\apps\git\current\cmd"),
            at("SCOOP", r"apps\git\current\cmd"),
        ]
    } else {
        ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"].map(|f| Some(f.into())).into()
    };
    more.extend(registry::git().map(|f| Some(f.join("cmd"))));
    let found = find(name, more.into_iter().flatten());
    // Only the shell can still know one. Its answer counts the next time.
    #[cfg(unix)]
    if found.is_none() {
        crate::login::now();
    }
    found
}

/// A variable of the user, also one that an installer set after we started. Only a whole path.
pub fn var(name: &str) -> Option<PathBuf> {
    let now = std::env::var_os(name).filter(|v| !v.is_empty());
    now.or_else(|| registry::variable(name)).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Adds the folders that installers put in PATH since we started to our own PATH, and so to that of every program we start
/// from now on. What we had stays, in the same order. Cheap enough to do before every start. On a Mac and Linux it only
/// begins to ask, the first time and when the settings of the shell changed: see [`settle`].
pub fn refresh() {
    #[cfg(unix)]
    crate::login::now();
    #[cfg(windows)]
    {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let now = std::env::var_os("PATH").unwrap_or_default();
        if let Some(new) = merged(&now, &registry::paths(), registry::variable) {
            // SAFETY: on Windows this is always safe, also while other threads read it.
            unsafe { std::env::set_var("PATH", new) };
        }
    }
}

#[cfg(windows)]
/// `now` with what it lacks of `saved` behind it. None: it lacks nothing.
fn merged(now: &OsString, saved: &[String], variable: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    let same = |f: &str| f.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    let mut has: Vec<String> = std::env::split_paths(now).map(|f| same(&f.to_string_lossy())).collect();
    let mut new = now.clone();
    for folder in saved.iter().flat_map(|s| s.split(';')) {
        let folder = expand(folder.trim().trim_matches('"'), &variable);
        // A name that nobody knows stays between its signs. And one that isn't whole would be a folder of the project.
        if folder.contains('%') || !Path::new(&folder).is_absolute() || has.contains(&same(&folder)) {
            continue;
        }
        has.push(same(&folder));
        if !new.is_empty() && !new.to_string_lossy().ends_with(';') {
            new.push(";");
        }
        new.push(&folder);
    }
    (new != *now).then_some(new)
}

#[cfg(windows)]
/// `%PNPM_HOME%\bin` becomes `C:\...\pnpm\bin`. The variable can be as new as the folder.
fn expand(text: &str, variable: &impl Fn(&str) -> Option<OsString>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let Some((name, behind)) = after.split_once('%') else {
            return out + "%" + after;
        };
        match variable(name).or_else(|| std::env::var_os(name)) {
            Some(value) => out.push_str(&value.to_string_lossy()),
            None => out.push_str(&format!("%{name}%")),
        }
        rest = behind;
    }
    out + rest
}

/// What Windows keeps for programs that start from now on. Only read.
#[cfg(windows)]
mod registry {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW,
    };

    const USER: &str = "Environment";
    const COMPUTER: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

    fn read(top: HKEY, key: &str, name: &str) -> Option<OsString> {
        let wide = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
        let (key, name) = (wide(key), wide(name));
        // With `%names%` as they are: those can be newer than what we know.
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut size = 0;
        // It can grow between the two calls.
        for _ in 0..4 {
            let mut text = vec![0u16; size as usize / 2 + 1];
            let mut bytes = (text.len() * 2) as u32;
            // SAFETY: both names end with a zero, and `bytes` is how many fit in `text`.
            let code = unsafe {
                RegGetValueW(top, key.as_ptr(), name.as_ptr(), flags, null_mut(), text.as_mut_ptr().cast(), &mut bytes)
            };
            match code {
                0 => {
                    text.truncate(bytes as usize / 2);
                    while text.last() == Some(&0) {
                        text.pop();
                    }
                    return Some(OsString::from_wide(&text)).filter(|t| !t.is_empty());
                }
                // ERROR_MORE_DATA
                234 => size = bytes,
                _ => return None,
            }
        }
        None
    }

    /// The PATH of the computer, and then that of the user, as Windows puts them together.
    pub fn paths() -> Vec<String> {
        [(HKEY_LOCAL_MACHINE, COMPUTER), (HKEY_CURRENT_USER, USER)]
            .into_iter()
            .filter_map(|(top, key)| read(top, key, "Path"))
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    /// Where the installer of Git for Windows says it put it, for one user or for all.
    pub fn git() -> impl Iterator<Item = std::path::PathBuf> {
        let tops = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter();
        tops.filter_map(|top| read(top, r"SOFTWARE\GitForWindows", "InstallPath")).map(Into::into)
    }

    pub fn variable(name: &str) -> Option<OsString> {
        read(HKEY_CURRENT_USER, USER, name).or_else(|| read(HKEY_LOCAL_MACHINE, COMPUTER, name))
    }
}

#[cfg(not(windows))]
mod registry {
    pub fn variable(_: &str) -> Option<std::ffi::OsString> {
        None
    }

    #[cfg(not(target_os = "macos"))]
    pub fn git() -> impl Iterator<Item = std::path::PathBuf> {
        std::iter::empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Inert files only. No shell, developer tool, Git executable or environment change.
    #[cfg(unix)]
    fn inert_git(folder: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join("git");
        std::fs::write(&path, "fixture only").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn mac_git_ignores_the_installer_shim_and_its_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let system = temp.path().join("usr/bin");
        let shim = inert_git(&system);
        let alias = temp.path().join("alias");
        let hard = temp.path().join("hard");
        std::fs::create_dir_all(&alias).unwrap();
        std::fs::create_dir_all(&hard).unwrap();
        std::os::unix::fs::symlink(&shim, alias.join("git")).unwrap();
        std::fs::hard_link(&shim, hard.join("git")).unwrap();
        assert_eq!(mac_git([system, alias, hard], &shim), None);
    }

    #[cfg(unix)]
    #[test]
    fn mac_git_skips_projects_and_finds_tools_installed_after_start() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let system = root.join("usr/bin");
        let shim = inert_git(&system);
        let project = root.join("project");
        let planted = inert_git(&project);
        keep_out(&project);
        let alias = root.join("alias");
        std::fs::create_dir_all(&alias).unwrap();
        std::os::unix::fs::symlink(&planted, alias.join("git")).unwrap();
        let tools = root.join("Library/Developer/CommandLineTools/usr/bin");
        let user = root.join("custom/bin");
        let paths = [system, project, alias, user.clone(), tools.clone()];
        assert_eq!(mac_git(paths.clone(), &shim), None);
        let apple = inert_git(&tools);
        assert_eq!(mac_git(paths.clone(), &shim), Some(apple.canonicalize().unwrap()));
        let custom = inert_git(&user);
        assert_eq!(mac_git(paths, &shim), Some(custom.canonicalize().unwrap()));
    }

    #[cfg(windows)]
    #[test]
    fn what_was_installed_since_the_start_is_added_once() {
        let now = OsString::from(r"C:\Windows\system32;C:\mine;.");
        let saved = [
            r"C:\WINDOWS\System32\;C:\Program Files\nodejs\".to_string(),
            r#"%PNPM_HOME%;"C:\with space";.\bin;node_modules\.bin;%NOBODY_KNOWS%\x;C:\Program Files\nodejs;"#
                .to_string(),
        ];
        let variable = |n: &str| (n == "PNPM_HOME").then(|| OsString::from(r"C:\pnpm"));
        let new = merged(&now, &saved, variable).unwrap();
        assert_eq!(new, r"C:\Windows\system32;C:\mine;.;C:\Program Files\nodejs\;C:\pnpm;C:\with space");
        assert_eq!(merged(&new, &saved, variable), None);
    }

    /// Reads the real registry, and changes only the PATH of this test.
    #[cfg(windows)]
    #[test]
    fn the_path_of_windows_comes_back() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        assert!(registry::paths().iter().any(|p| p.to_lowercase().contains("system32")));
        // SAFETY: on Windows this is always safe.
        unsafe { std::env::set_var("PATH", r"C:\only this") };
        refresh();
        let all = folders();
        assert_eq!(all[0], Path::new(r"C:\only this"));
        assert!(all.iter().any(|f| inside(f, &system)), "{all:?}");
        assert!(find("cmd.exe", []).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_disk_that_doesnt_say_when_a_folder_was_made_keeps_the_project_out() {
        let (then, later) = (std::time::UNIX_EPOCH, std::time::UNIX_EPOCH + std::time::Duration::from_secs(1));
        for (project, other, kept) in [
            ((1, 7, None), (1, 7, None), true),
            ((1, 7, Some(then)), (1, 7, None), true),
            ((1, 7, None), (1, 7, Some(then)), true),
            ((1, 7, Some(then)), (1, 7, Some(then)), true),
            ((1, 7, Some(then)), (1, 7, Some(later)), false),
            ((1, 7, None), (1, 8, None), false),
            ((1, 7, None), (2, 7, None), false),
        ] {
            let project = Out { path: PathBuf::from("/a/project"), id: Some(project) };
            // The same folder with another name, so only its number can tell.
            let at = Ways { paths: [PathBuf::from("/b/tool"), PathBuf::from("/b/tool")], ids: vec![other] };
            assert_eq!(project.has(&at), kept, "{:?} {other:?}", project.id);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_new_folder_with_the_number_of_a_project_that_is_gone() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let (project, moved) = (dir.path().join("project"), dir.path().join("moved"));
        std::fs::create_dir(&project).unwrap();
        keep_out(&project);
        // With another name it's still that project.
        std::fs::rename(&project, &moved).unwrap();
        assert!(!allowed(&moved.join("tool")));
        let number = moved.metadata().unwrap().ino();
        std::fs::remove_dir(&moved).unwrap();
        // The moment goes in steps of some milliseconds.
        std::thread::sleep(std::time::Duration::from_millis(50));
        for i in 0..50 {
            let new = dir.path().join(format!("new {i}"));
            std::fs::create_dir(&new).unwrap();
            assert!(allowed(&new.join("tool")), "{i}");
            if new.metadata().unwrap().ino() == number {
                return;
            }
        }
        eprintln!("Not tried: this disk gives no number twice.");
    }

    #[test]
    fn nothing_is_found_where_an_agent_can_write() {
        let dir = tempfile::tempdir().unwrap();
        let (project, tools) = (dir.path().join("Project"), dir.path().join("Project tools"));
        for folder in [&project, &tools] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("tool-x.exe"), "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                // The mark is what makes it a program.
                assert_eq!(find("tool-x.exe", [folder.clone()]), None);
                std::fs::set_permissions(folder.join("tool-x.exe"), std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        assert_eq!(find("tool-x.exe", [project.clone(), tools.clone()]), Some(project.join("tool-x.exe")));
        keep_out(&project);
        assert_eq!(find("tool-x.exe", [project.clone(), tools.clone()]), Some(tools.join("tool-x.exe")));
        assert!(!allowed(&tools.join("../Project/tool-x.exe")) && !allowed(Path::new("tool-x.exe")));
        // The whole home folder as a project.
        let home = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap());
        keep_out(&home);
        assert!(allowed(&home.join("some tool")));
        // A disk that takes other capitals for the same name: that of Windows, and most of a Mac.
        let other = dir.path().join("PROJECT").join("TOOL-X.exe");
        assert_eq!(ignores_case(dir.path()), other.is_file());
        assert_eq!(allowed(&other), !other.is_file());
        assert!(!cfg!(windows) || other.is_file());
    }
}
