//! A user with a project, an agent in a copy of it, and an engine between them. All in a temporary folder.
#![allow(dead_code)]

mod launch;

use git::{Copy, Git};
use protocol::{FileChange, Problem, ProblemKind, Project};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::time::SystemTime;

pub struct World {
    pub dir: tempfile::TempDir,
    /// The user's folder. With a space and letters of another alphabet, as real folders have.
    pub user: PathBuf,
    pub git: Git,
    pub project: Project,
}

/// The only place in these tests that starts programs. Without the flag every one of them opens a window on the screen of
/// the user.
pub fn program(exe: impl AsRef<std::ffi::OsStr>) -> Command {
    own_settings();
    let mut c = Command::new(exe);
    launch::isolate(&mut c, std::env::var_os("GIT_CONFIG_GLOBAL").unwrap());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

/// Nothing here may see or change the Git settings of whoever runs the tests.
///
/// All tests of one file share these, at the same moment, and Windows can't put a new file in the place of one that another Git
/// reads. So nobody writes in it later on. The filter `stops` is always there: one of the user, as Git LFS is, that can't
/// give a file. It does nothing without a `.gitattributes` that names it.
pub fn own_settings() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // A marker or a path inherited from the caller says nothing about who owns that file.
        // Keep this one for children that can outlive the test process.
        let file = tempfile::Builder::new()
            .prefix("savrion-test-")
            .suffix(".gitconfig")
            .tempfile()
            .unwrap()
            .into_temp_path()
            .keep()
            .unwrap();
        let user = "[user]\n\tname = Jan de Tester\n\temail = jan@example.invalid\n";
        let filter = "[filter \"stops\"]\n\tclean = cat\n\tsmudge = false\n\trequired = true\n";
        fs::write(&file, format!("{user}{filter}")).unwrap();
        // SAFETY: every test comes here before it does anything else, and all others wait until this is done.
        unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", file);
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
    });
}

pub fn sh_out(dir: &Path, args: &[&str]) -> std::process::Output {
    // Nothing should still be updating the fixture while a test compares every file in .git.
    let run = || {
        program("git")
            .current_dir(dir)
            .args(["-c", "core.longpaths=true", "-c", "maintenance.auto=false", "-c", "gc.auto=0"])
            .args(args)
            .output()
            .unwrap()
    };
    let out = run();
    // On Windows another program, such as a virus scanner, can hold our file with settings for a moment. Then Git stops
    // before it has done anything.
    if cfg!(windows)
        && !out.status.success()
        && String::from_utf8_lossy(&out.stderr).contains("unknown error occurred while reading the configuration files")
    {
        std::thread::sleep(std::time::Duration::from_millis(500));
        return run();
    }
    out
}

/// Git as the user types it.
pub fn sh(dir: &Path, args: &[&str]) -> String {
    let o = sh_out(dir, args);
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim_end().to_string()
}

pub fn write(top: &Path, name: &str, text: impl AsRef<[u8]>) {
    let p = top.join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, text.as_ref()).unwrap();
    // Git skips hooks without an execute bit on Unix, even those with a shebang.
    #[cfg(unix)]
    if (name.starts_with("hooks/") || name.starts_with(".git/hooks/")) && text.as_ref().starts_with(b"#!") {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

pub fn read(top: &Path, name: &str) -> Vec<u8> {
    fs::read(top.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn read_text(top: &Path, name: &str) -> String {
    String::from_utf8(read(top, name)).unwrap()
}

/// 40 lines, some of them changed.
pub fn lines(changed: &[(usize, &str)]) -> String {
    let line = |i| changed.iter().find(|c| c.0 == i).map_or(format!("line {i}"), |c| c.1.to_string());
    (1..=40).map(|i| line(i) + "\n").collect()
}

pub fn commit_all(dir: &Path, message: &str) {
    sh(dir, &["add", "-A"]);
    sh(dir, &["commit", "-qm", message]);
}

impl World {
    pub fn empty() -> World {
        own_settings();
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("Mijn projéct 文件");
        fs::create_dir(&user).unwrap();
        let git = Git::new(dir.path().join("data")).unwrap();
        let project = Project {
            id: "p".into(),
            name: "P".into(),
            folder: user.to_string_lossy().into_owned(),
            base: None,
            tasks: 0,
            used: String::new(),
            works: None,
        };
        World { dir, user, git, project }
    }

    /// A repository with a few files and one commit.
    pub fn new() -> World {
        let mut w = World::empty();
        sh(&w.user, &["init", "-q", "-b", "main"]);
        sh(&w.user, &["config", "core.autocrlf", "false"]);
        write(&w.user, ".gitignore", "*.local\n.env\nbuild/\n");
        for f in ["a", "b", "c", "dead"] {
            write(&w.user, &format!("src/{f}.ts"), lines(&[]));
        }
        commit_all(&w.user, "base");
        w.project.base = w.git.look(&w.user).unwrap().base;
        w
    }

    /// A folder with documents, without Git.
    pub fn documents() -> World {
        let w = World::empty();
        write(&w.user, "Brief aan oma.docx", docx(1));
        write(&w.user, "cijfers/2026.xlsx", docx(2));
        write(&w.user, "notes.txt", lines(&[]).replace('\n', "\r\n"));
        write(&w.user, "unix.txt", lines(&[]));
        w
    }

    pub fn copy(&self, task: &str) -> Copy {
        self.git.copy(&self.project, &task.to_string()).unwrap()
    }

    pub fn merge(&self, task: &str, c: &Copy) -> Result<git::Merged, Problem> {
        self.git.merge(&self.project, &task.to_string(), &c.start, &self.seen(task, c), "Made by a task")
    }

    /// The user looks at the changes.
    pub fn seen(&self, task: &str, c: &Copy) -> String {
        self.git.files(&task.to_string(), &c.start).unwrap().1
    }

    pub fn files(&self, task: &str, c: &Copy) -> Vec<FileChange> {
        self.git.files(&task.to_string(), &c.start).unwrap().0
    }

    /// Both questions say no, with this kind and this word, and nothing of the user changes.
    pub fn refused(&self, task: &str, c: &Copy, kind: ProblemKind, word: &str) {
        let before = all(&self.user);
        let can = self.git.can_merge(&self.project, &task.to_string(), &c.start, &self.seen(task, c));
        for p in [can.unwrap_err(), self.merge(task, c).unwrap_err()] {
            assert!(p.kind == kind && p.text.contains(word), "wanted {kind:?} with {word}, got {p:?}");
        }
        assert_same(&before, &all(&self.user));
    }
}

/// Not a real document, but bytes like one: every value, with line ends that nobody may touch.
pub fn docx(seed: u8) -> Vec<u8> {
    let mut b = b"PK\x03\x04\x14\0".to_vec();
    b.extend((0..20_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8 ^ seed));
    b.extend(b"\r\n\n\r\x00\r\n");
    b
}

pub type All = BTreeMap<String, (Vec<u8>, SystemTime)>;

/// Every file in a folder, `.git` too, with its time.
pub fn all(top: &Path) -> All {
    fn walk(dir: &Path, rel: &str, found: &mut All) {
        // A Git of an engine that was killed can still take its own files and folders away.
        let list = match fs::read_dir(dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !rel.is_empty() => return,
            list => list.unwrap(),
        };
        for e in list {
            let e = e.unwrap();
            let name = format!("{rel}{}", e.file_name().to_string_lossy());
            let kind = e.file_type().unwrap();
            if kind.is_symlink() {
                found.insert(name, (b"link".to_vec(), SystemTime::UNIX_EPOCH));
            } else if kind.is_dir() {
                found.insert(format!("{name}/"), (vec![], SystemTime::UNIX_EPOCH));
                walk(&e.path(), &format!("{name}/"), found);
            } else {
                let time = match e.metadata() {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    about => about.unwrap().modified().unwrap(),
                };
                found.insert(name, (fs::read(e.path()).unwrap_or_default(), time));
            }
        }
    }
    let mut found = All::new();
    walk(top, "", &mut found);
    found
}

/// The same, without the folder `.git`.
pub fn visible(top: &Path) -> All {
    let mut a = all(top);
    a.retain(|k, _| !k.starts_with(".git/"));
    a
}

pub fn bytes(a: &All) -> BTreeMap<&String, &Vec<u8>> {
    a.iter().map(|(k, v)| (k, &v.0)).collect()
}

#[track_caller]
pub fn assert_same(a: &All, b: &All) {
    let mut differs: Vec<String> = a
        .iter()
        .filter(|(k, v)| b.get(*k) != Some(v))
        .map(|(k, v)| match b.get(k) {
            None => format!("- {k} missing"),
            Some(other) if other.0 != v.0 => format!("- {k} contents changed"),
            Some(other) => format!("- {k} time {:?} instead of {:?}", other.1, v.1),
        })
        .collect();
    differs.extend(b.keys().filter(|k| !a.contains_key(*k)).map(|k| format!("+ {k}")));
    assert!(differs.is_empty(), "{differs:#?}");
}

#[track_caller]
pub fn assert_same_bytes(a: &All, b: &All) {
    let still = |a: &All| a.iter().map(|(k, v)| (k.clone(), (v.0.clone(), SystemTime::UNIX_EPOCH))).collect();
    assert_same(&still(a), &still(b));
}

/// A link to a folder that every Windows account may make.
pub fn junction(link: &Path, to: &Path) {
    if cfg!(windows) {
        let path = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let o = program("cmd").args(["/c", "mklink", "/J", &path(link), &path(to)]).output().unwrap();
        assert!(o.status.success(), "{o:?}");
    } else {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, link).unwrap();
    }
}

/// Runs one ignored test of this test file as another process.
pub fn child(name: &str, dir: &Path) -> Command {
    let mut c = program(std::env::current_exe().unwrap());
    c.args(["--exact", name, "--nocapture", "--ignored"]).env("SAVRION_DIR", dir);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c
}
