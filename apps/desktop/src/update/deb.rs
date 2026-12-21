//! A copy installed from the .deb. Its files belong to the system, so Savrion can't swap them itself. It fetches the
//! new .deb and checks it like every other download (the signed list, then the size and SHA-256), and after the user
//! clicks Restart it hands that file to the system's installer: `pkexec apt-get install`, which asks for the computer's
//! password in the desktop's own window. Nothing runs as root without that. A failed or cancelled install leaves the old
//! version, which opens again. docs/RELEASE.md has the trade-offs.
//!
//! Without pkexec or apt-get Savrion only says that a new version is out, with a link, as before. When pkexec can't ask
//! (no password window in this desktop session) the .deb opens in the desktop's software installer instead.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The name of the package in packaging/linux/bundle.sh.
const PACKAGE: &str = "savrion";
/// Where dpkg keeps the list of the files of each installed package.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const INFO: &str = "/var/lib/dpkg/info";
/// Only these folders: a `pkexec` earlier in PATH could be anyone's.
#[cfg_attr(not(unix), allow(dead_code))]
const SYSTEM: [&str; 2] = ["/usr/bin", "/bin"];
/// Next to the download: the helper opened the .deb in the software installer, so the next start says that.
#[cfg_attr(not(unix), allow(dead_code))]
pub const HANDED: &str = "handed.txt";

/// The package owns this program: dpkg lists it among its files. `info`: dpkg's folder, see [`INFO`].
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn owned(info: &Path, exe: &Path) -> bool {
    [format!("{PACKAGE}.list"), format!("{PACKAGE}:amd64.list")]
        .iter()
        .any(|name| std::fs::read_to_string(info.join(name)).is_ok_and(|list| listed(&list, exe)))
}

fn listed(list: &str, exe: &Path) -> bool {
    exe.has_root() && list.lines().any(|line| Path::new(line) == exe)
}

/// The programs that install a .deb with the user's approval.
#[derive(Debug, Clone, PartialEq)]
pub struct Tools {
    pub pkexec: PathBuf,
    pub apt: PathBuf,
}

/// Both programs from the system's own folders, or None.
#[cfg(unix)]
pub fn tools() -> Option<Tools> {
    use std::os::unix::fs::PermissionsExt;
    let runs = |p: &Path| {
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    let folders: Vec<&Path> = SYSTEM.iter().map(Path::new).collect();
    tools_in(&folders, runs)
}

/// `runs`: the file is there and can run.
pub fn tools_in(folders: &[&Path], runs: impl Fn(&Path) -> bool) -> Option<Tools> {
    let find = |name: &str| {
        folders
            .iter()
            .map(|f| f.join(name))
            .find(|p| p.has_root() && runs(p))
    };
    Some(Tools {
        pkexec: find("pkexec")?,
        apt: find("apt-get")?,
    })
}

/// What runs: pkexec with apt-get and the checked file. apt-get reads a path with a `/` as a file, not a package name.
/// `--no-remove`: it stops instead of removing other packages. `--yes`: the password window is the one question, and a
/// missing dependency comes from the system's own sources.
pub fn command(tools: &Tools, deb: &Path) -> Option<(PathBuf, Vec<OsString>)> {
    if !deb.has_root() || deb.extension().is_none_or(|e| e != "deb") {
        return None;
    }
    let args = [
        tools.apt.as_os_str(),
        "install".as_ref(),
        "--yes".as_ref(),
        "--no-remove".as_ref(),
        deb.as_os_str(),
    ];
    Some((
        tools.pkexec.clone(),
        args.iter().map(|a| a.into()).collect(),
    ))
}

/// How pkexec ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Installed,
    /// The user closed the password window.
    Cancelled,
    /// pkexec couldn't ask, or the user may not install software.
    NoApproval,
    /// apt-get or dpkg failed, or pkexec didn't start.
    Failed,
}

/// pkexec's exit codes: 126 when the window was dismissed, 127 when it couldn't ask or wasn't allowed. Otherwise the
/// exit code of apt-get.
pub fn outcome(code: Option<i32>) -> Done {
    match code {
        Some(0) => Done::Installed,
        Some(126) => Done::Cancelled,
        Some(127) => Done::NoApproval,
        _ => Done::Failed,
    }
}

/// The value after `name` in the helper's arguments.
pub fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_that_dpkg_lists_belongs_to_the_package() {
        let d = tempfile::tempdir().unwrap();
        let exe = Path::new("/opt/savrion/savrion");
        assert!(!owned(d.path(), exe), "no list at all");
        std::fs::write(
            d.path().join("savrion.list"),
            "/.\n/opt\n/opt/savrion\n/opt/savrion/savrion-engine\n/usr/bin/savrion\n",
        )
        .unwrap();
        assert!(!owned(d.path(), exe), "only the engine and the link");
        std::fs::write(
            d.path().join("savrion.list"),
            "/.\n/opt/savrion\n/opt/savrion/savrion\n/opt/savrion/savrion-engine\n",
        )
        .unwrap();
        assert!(owned(d.path(), exe));
        assert!(!owned(d.path(), Path::new("/opt/savrion/savrion-engine2")));
        assert!(
            !owned(d.path(), Path::new("opt/savrion/savrion")),
            "relative"
        );
        let other = tempfile::tempdir().unwrap();
        std::fs::write(
            other.path().join("savrion:amd64.list"),
            "/opt/savrion/savrion\n",
        )
        .unwrap();
        assert!(owned(other.path(), exe), "multiarch name");
        std::fs::write(other.path().join("savrion-other.list"), "/x/savrion\n").unwrap();
        assert!(
            !owned(other.path(), Path::new("/x/savrion")),
            "another package"
        );
    }

    #[test]
    fn the_tools_come_from_system_folders_only() {
        let usr = Path::new("/usr/bin");
        let bin = Path::new("/bin");
        let all = |_: &Path| true;
        assert_eq!(
            tools_in(&[usr, bin], all),
            Some(Tools {
                pkexec: usr.join("pkexec"),
                apt: usr.join("apt-get"),
            })
        );
        let only_bin = |p: &Path| p.starts_with("/bin");
        assert_eq!(
            tools_in(&[usr, bin], only_bin).unwrap().pkexec,
            bin.join("pkexec")
        );
        let no_pkexec = |p: &Path| !p.ends_with("pkexec");
        assert_eq!(tools_in(&[usr, bin], no_pkexec), None);
        let no_apt = |p: &Path| !p.ends_with("apt-get");
        assert_eq!(tools_in(&[usr, bin], no_apt), None);
        assert_eq!(
            tools_in(&[Path::new("bin")], all),
            None,
            "a relative folder"
        );
    }

    #[test]
    fn apt_gets_exactly_the_checked_file() {
        let tools = Tools {
            pkexec: "/usr/bin/pkexec".into(),
            apt: "/usr/bin/apt-get".into(),
        };
        let deb = Path::new("/home/a/.savrion/update/Savrion-linux-x64.deb");
        let (program, args) = command(&tools, deb).unwrap();
        assert_eq!(program, Path::new("/usr/bin/pkexec"));
        let args: Vec<_> = args.iter().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(
            args,
            [
                "/usr/bin/apt-get",
                "install",
                "--yes",
                "--no-remove",
                "/home/a/.savrion/update/Savrion-linux-x64.deb"
            ]
        );
        // A relative name would be read as a package from the internet, or as an option.
        assert_eq!(command(&tools, Path::new("Savrion-linux-x64.deb")), None);
        assert_eq!(command(&tools, Path::new("-o=x.deb")), None);
        assert_eq!(command(&tools, Path::new("/tmp/Savrion.tar.gz")), None);
    }

    #[test]
    fn pkexec_says_how_it_ended() {
        assert_eq!(outcome(Some(0)), Done::Installed);
        assert_eq!(outcome(Some(126)), Done::Cancelled);
        assert_eq!(outcome(Some(127)), Done::NoApproval);
        assert_eq!(outcome(Some(100)), Done::Failed, "apt-get failed");
        assert_eq!(outcome(Some(1)), Done::Failed);
        assert_eq!(outcome(None), Done::Failed, "ended by a signal");
    }

    #[test]
    fn the_helper_reads_its_values() {
        let args: Vec<String> = [
            "--finish-update",
            "--deb",
            "/a.deb",
            "--sha256",
            "ab",
            "--open",
        ]
        .map(String::from)
        .into();
        assert_eq!(value(&args, "--deb"), Some("/a.deb"));
        assert_eq!(value(&args, "--sha256"), Some("ab"));
        assert_eq!(value(&args, "--open"), None);
        assert_eq!(value(&args, "--tray"), None);
    }
}
