//! A copy installed from the .deb. Its files belong to the system, so Savrion can't swap them itself. It fetches the
//! new .deb and checks it like every other download, and after the user clicks Restart it asks for the computer's password
//! with `pkexec`, in the desktop's own window. Nothing runs as root without that. A failed or cancelled install leaves
//! the old version, which opens again. docs/RELEASE.md has the trade-offs.
//!
//! **What runs as root is the installed Savrion itself** (`/opt/savrion/savrion --install-deb`), which only root can
//! change, and not apt-get with a file of the user. The download lies in the user's own folder, where any program of the
//! user can change it at any moment, also between a check and apt-get. So root never opens that file or hears its name:
//! - The user's side sends the signed list and then the bytes of the .deb through stdin ([`send`]).
//! - Root checks the signature with the key inside the installed program, and that the version is newer. It writes the
//!   bytes to a new folder that only root can enter, and compares their size and sum with the signed list ([`receive`]).
//! - Only then apt-get installs that copy. The command line is fixed, apart from the random name of root's own folder.
//!
//! Without pkexec or apt-get Savrion only says that a new version is out, with a link, as before.

use super::{here, release};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The argument of the part that runs as root. It must come first.
#[cfg_attr(not(unix), allow(dead_code))]
pub const ROOT: &str = "--install-deb";
/// The name of the package in packaging/linux/bundle.sh.
const PACKAGE: &str = "savrion";
/// Which signed list. See `release::PLATFORMS`.
const PLATFORM: &str = "linux-x64-deb";
/// Where dpkg keeps the list of the files of each installed package.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const INFO: &str = "/var/lib/dpkg/info";
/// Only these folders: a `pkexec` earlier in PATH could be anyone's.
#[cfg_attr(not(unix), allow(dead_code))]
const SYSTEM: [&str; 2] = ["/usr/bin", "/bin"];
/// As in update.rs, where the list is fetched.
const LONGEST_LIST: u32 = 1 << 16;

/// The package owns this program: dpkg lists it among its files. `info`: dpkg's folder, see [`INFO`].
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn owned(info: &Path, exe: &Path) -> bool {
    [format!("{PACKAGE}.list"), format!("{PACKAGE}:amd64.list")]
        .iter()
        .any(|name| fs::read_to_string(info.join(name)).is_ok_and(|list| listed(&list, exe)))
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
        fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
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

/// Only root can change this program, and every folder it is in. Otherwise it may not become root.
#[cfg(unix)]
pub fn only_root_writes(exe: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    exe.has_root()
        && exe.ancestors().all(|p| {
            fs::symlink_metadata(p)
                .is_ok_and(|m| !m.is_symlink() && m.uid() == 0 && m.mode() & 0o022 == 0)
        })
}

/// What root runs. apt-get reads a path with a `/` as a file, not a package name. `--no-remove`: it stops instead of
/// removing other packages. `--yes`: the password window is the one question, and a missing dependency comes from the
/// system's own sources. `deb`: root's own checked copy.
pub fn apt_args(deb: &Path) -> Option<[OsString; 4]> {
    let right = deb.has_root() && deb.extension().is_some_and(|e| e == "deb");
    right.then(|| {
        [
            "install".into(),
            "--yes".into(),
            "--no-remove".into(),
            deb.into(),
        ]
    })
}

/// The user's side: the signed list with its length in front, then the .deb.
pub fn send(to: &mut impl Write, list: &[u8], deb: &mut impl Read) -> io::Result<()> {
    let long = u32::try_from(list.len()).map_err(io::Error::other)?;
    to.write_all(&long.to_be_bytes())?;
    to.write_all(list)?;
    io::copy(deb, to)?;
    to.flush()
}

/// Root's side: the checked .deb in `folder`, which only root can enter. Nothing of what comes in counts before its
/// signature holds, and the bytes that were summed are the ones that are kept. `mine`: the installed version.
pub fn receive(
    from: &mut impl Read,
    folder: &Path,
    keys: &[release::Key],
    mine: release::Version,
) -> io::Result<PathBuf> {
    let mut long = [0; 4];
    from.read_exact(&mut long)?;
    let long = u32::from_be_bytes(long);
    if long > LONGEST_LIST {
        return Err(io::Error::other("The list is too long."));
    }
    let mut list = vec![0; long as usize];
    from.read_exact(&mut list)?;
    let r = release::read(&list, PLATFORM, keys, here::signed)
        .ok_or_else(|| io::Error::other("The list isn't signed for this."))?;
    if release::version(&r.version) <= Some(mine) {
        return Err(io::Error::other("It isn't newer than what is installed."));
    }
    let file = folder.join("savrion.deb");
    let mut to = fs::File::create_new(&file)?;
    let mut sum = here::Sum::new().ok_or_else(|| io::Error::other("no SHA-256"))?;
    let mut part = vec![0; 1 << 16];
    let mut left = from.take(r.size);
    let mut came = 0u64;
    loop {
        let n = left.read(&mut part)?;
        if n == 0 {
            break;
        }
        came += n as u64;
        sum.add(&part[..n]);
        to.write_all(&part[..n])?;
    }
    to.sync_all()?;
    let sum = sum.done().ok_or_else(|| io::Error::other("no SHA-256"))?;
    if came != r.size || here::hex(&sum) != r.sha256 {
        return Err(io::Error::other("It isn't what was signed."));
    }
    Ok(file)
}

/// The part that runs as root, started by pkexec. Returns the exit code, never one of pkexec's own (126, 127).
#[cfg(unix)]
pub fn install_as_root(keys: &[release::Key], mine: release::Version) -> i32 {
    use std::os::unix::fs::DirBuilderExt;
    use std::process::Stdio;
    // SAFETY: a plain call without pointers.
    if unsafe { libc::geteuid() } != 0 {
        return 1;
    }
    let Some(tools) = tools() else { return 1 };
    // Only root can write in /var/cache, so nobody else can have made it, and `create` refuses one that is there.
    let name = format!("savrion-update.{:016x}", {
        use std::hash::BuildHasher;
        std::hash::RandomState::new().hash_one(0)
    });
    let folder = Path::new("/var/cache").join(name);
    if fs::DirBuilder::new().mode(0o700).create(&folder).is_err() {
        return 1;
    }
    let done = receive(&mut io::stdin().lock(), &folder, keys, mine)
        .ok()
        .and_then(|deb| apt_args(&deb))
        .and_then(|args| {
            crate::hidden::command(&tools.apt)
                .args(args)
                .env_clear()
                .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
                .env("LC_ALL", "C")
                .env("DEBIAN_FRONTEND", "noninteractive")
                .current_dir("/")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .ok()
        })
        .is_some_and(|s| s.success());
    let _ = fs::remove_dir_all(&folder);
    i32::from(!done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_that_dpkg_lists_belongs_to_the_package() {
        let d = tempfile::tempdir().unwrap();
        let exe = Path::new("/opt/savrion/savrion");
        assert!(!owned(d.path(), exe), "no list at all");
        fs::write(
            d.path().join("savrion.list"),
            "/.\n/opt\n/opt/savrion\n/opt/savrion/savrion-engine\n/usr/bin/savrion\n",
        )
        .unwrap();
        assert!(!owned(d.path(), exe), "only the engine and the link");
        fs::write(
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
        fs::write(
            other.path().join("savrion:amd64.list"),
            "/opt/savrion/savrion\n",
        )
        .unwrap();
        assert!(owned(other.path(), exe), "multiarch name");
        fs::write(other.path().join("savrion-other.list"), "/x/savrion\n").unwrap();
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
    fn apt_gets_exactly_roots_own_file() {
        let deb = Path::new("/var/cache/savrion-update.1/savrion.deb");
        let args = apt_args(deb).unwrap();
        let args: Vec<_> = args.iter().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(
            args,
            [
                "install",
                "--yes",
                "--no-remove",
                "/var/cache/savrion-update.1/savrion.deb"
            ]
        );
        // A relative name would be read as a package from the internet, or as an option.
        for bad in ["savrion.deb", "-o=x.deb", "/tmp/Savrion.tar.gz"] {
            assert_eq!(apt_args(Path::new(bad)), None, "{bad}");
        }
    }

    /// A list for these bytes, signed with a key made for this test, and that key.
    fn signed_list(version: &str, platform: &str, bytes: &[u8]) -> (Vec<release::Key>, Vec<u8>) {
        use p256::ecdsa::{Signature, signature::Signer};
        let (key, public) = super::super::portable::tests::test_key();
        let mut sum = here::Sum::new().unwrap();
        sum.add(bytes);
        let json = format!(
            r#"{{"what":"savrion {platform}","version":"{version}","file":"Savrion-linux-x64.deb","size":{},"sha256":"{}"}}"#,
            bytes.len(),
            here::hex(&sum.done().unwrap())
        );
        let signature: Signature = key.sign(json.as_bytes());
        let list = format!("{}\n{json}", here::hex(&signature.to_bytes()));
        (vec![release::Key::new(public)], list.into_bytes())
    }

    const DEB: &[u8] = b"!<arch>\ndebian-binary and the rest";
    const MINE: release::Version = (0, 1, 1);

    fn sent(list: &[u8], mut deb: &[u8]) -> Vec<u8> {
        let mut all = vec![];
        send(&mut all, list, &mut deb).unwrap();
        all
    }

    #[test]
    fn root_keeps_only_the_signed_bytes_of_a_newer_version() {
        let (keys, list) = signed_list("0.2.0", PLATFORM, DEB);
        let d = tempfile::tempdir().unwrap();
        let file = receive(&mut &sent(&list, DEB)[..], d.path(), &keys, MINE).unwrap();
        assert_eq!(file, d.path().join("savrion.deb"));
        assert_eq!(fs::read(file).unwrap(), DEB);
        // What comes after the signed size is never read.
        let more = [DEB, b"more"].concat();
        let d = tempfile::tempdir().unwrap();
        let file = receive(&mut &sent(&list, &more)[..], d.path(), &keys, MINE).unwrap();
        assert_eq!(fs::read(file).unwrap(), DEB);
    }

    /// The user's file was swapped after the last check there, or somebody else calls the part that runs as root.
    #[test]
    fn root_refuses_everything_that_was_not_signed() {
        let (keys, list) = signed_list("0.2.0", PLATFORM, DEB);
        let refused = |came: &[u8], keys: &[release::Key], mine| {
            let d = tempfile::tempdir().unwrap();
            receive(&mut &came[..], d.path(), keys, mine).is_err()
        };
        let mut swapped = DEB.to_vec();
        swapped[12] ^= 1;
        assert!(refused(&sent(&list, &swapped), &keys, MINE), "other bytes");
        assert!(refused(&sent(&list, &DEB[1..]), &keys, MINE), "cut off");
        assert!(refused(&sent(&list, b""), &keys, MINE), "nothing");
        // A list of somebody else for their own bytes.
        let mut text = String::from_utf8(list.clone()).unwrap();
        text = text.replace("0.2.0", "0.3.0");
        assert!(
            refused(&sent(text.as_bytes(), DEB), &keys, MINE),
            "changed list"
        );
        assert!(
            refused(&sent(&list, DEB), &[release::Key::new("00".repeat(64))], MINE),
            "another key"
        );
        assert!(refused(&sent(&list, DEB), &[], MINE), "no key");
        // An old version with holes in it, signed at the time, and a list for another kind of file.
        assert!(
            refused(&sent(&list, DEB), &keys, (0, 2, 0)),
            "the same version"
        );
        assert!(
            refused(&sent(&list, DEB), &keys, (0, 10, 0)),
            "an older one"
        );
        let (keys, list) = signed_list("0.2.0", "linux-x64", DEB);
        assert!(refused(&sent(&list, DEB), &keys, MINE), "another platform");
        // Not even a list.
        assert!(refused(b"", &keys, MINE));
        assert!(refused(&[0, 0, 0, 9, 1], &keys, MINE));
        assert!(refused(&u32::MAX.to_be_bytes(), &keys, MINE));
    }

    #[test]
    fn a_file_that_is_there_already_is_never_written_through() {
        let (keys, list) = signed_list("0.2.0", PLATFORM, DEB);
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("savrion.deb"), "somebody's").unwrap();
        assert!(receive(&mut &sent(&list, DEB)[..], d.path(), &keys, MINE).is_err());
        assert_eq!(
            fs::read(d.path().join("savrion.deb")).unwrap(),
            b"somebody's"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_a_user_can_change_never_becomes_root() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("savrion");
        fs::write(&exe, "").unwrap();
        assert!(!only_root_writes(&exe));
        assert!(!only_root_writes(Path::new("savrion")));
        assert!(!only_root_writes(Path::new("/no/such/savrion")));
    }
}
