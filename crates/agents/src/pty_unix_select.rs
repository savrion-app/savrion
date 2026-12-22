//! Shell selection for a user-opened embedded Unix terminal. No process or file access here.

use std::io;

#[derive(Clone, Copy)]
pub enum Host {
    Mac,
    Linux,
}

#[derive(Debug)]
pub struct Shell {
    pub program: &'static str,
    pub arguments: &'static [&'static str],
}

/// Only an embedded PTY backend may receive a selection. The implementation must
/// check the resolved executable and exclude writable projects and task copies.
pub trait EmbeddedPty<T> {
    fn trusted_executable(&mut self, path: &'static str) -> bool;
    fn attach(&mut self, shell: Shell) -> io::Result<T>;
}

const SH: [&str; 2] = ["/bin/sh", "/usr/bin/sh"];
const ZSH: [&str; 2] = ["/bin/zsh", "/usr/bin/zsh"];
const BASH: [&str; 2] = ["/bin/bash", "/usr/bin/bash"];

pub fn open<T>(
    host: Host,
    wanted: &str,
    login_shell: Option<&str>,
    backend: Option<&mut dyn EmbeddedPty<T>>,
) -> io::Result<T> {
    let Some(pty) = backend else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "The embedded terminal is not available on this system yet.",
        ));
    };
    let order = match host {
        Host::Mac => [ZSH, BASH, SH],
        Host::Linux => [BASH, ZSH, SH],
    };
    // Keep literal program names separate from arguments. No PATH search,
    // shell expansion, command strings, login commands or terminal emulator.
    let all = || order.into_iter().flatten();
    let candidates: Vec<_> = match wanted {
        "" => {
            let preferred = all().find(|p| Some(*p) == login_shell);
            preferred
                .into_iter()
                .chain(all().filter(|p| Some(*p) != preferred))
                .collect()
        }
        "bash" => BASH.to_vec(),
        "zsh" => ZSH.to_vec(),
        "sh" => SH.to_vec(),
        path => match all().find(|p| *p == path) {
            Some(program) => vec![program],
            None => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Choose a supported shell without arguments.",
                ));
            }
        },
    };
    let program = candidates
        .into_iter()
        .find(|path| pty.trusted_executable(path))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "No matching system shell is available.",
            )
        })?;
    // The settings that a terminal of this system reads too. On a Mac that includes those of a login shell, and there
    // Homebrew adds its folder. On Linux the session of the user has read those already.
    let arguments: &[&str] = match host {
        Host::Mac => &["-l", "-i"],
        Host::Linux => &["-i"],
    };
    // Once an attachment is attempted it cannot safely be retried with another shell.
    pty.attach(Shell {
        program,
        arguments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        files: Vec<&'static str>,
        checked: Vec<&'static str>,
        attached: Vec<Shell>,
        fail: bool,
    }

    impl EmbeddedPty<()> for Fake {
        fn trusted_executable(&mut self, path: &'static str) -> bool {
            self.checked.push(path);
            self.files.contains(&path)
        }

        fn attach(&mut self, shell: Shell) -> io::Result<()> {
            self.attached.push(shell);
            if self.fail {
                Err(io::Error::other("example attachment failure"))
            } else {
                Ok(())
            }
        }
    }

    fn inventory() -> Fake {
        Fake {
            files: vec!["/bin/sh", "/bin/bash", "/bin/zsh", "/usr/bin/bash"],
            ..Fake::default()
        }
    }

    #[test]
    fn defaults_use_a_direct_interactive_shell_without_a_command() {
        for (host, expected, arguments) in [
            (Host::Mac, "/bin/zsh", &["-l", "-i"][..]),
            (Host::Linux, "/bin/bash", &["-i"]),
        ] {
            let mut fake = inventory();
            open(host, "", None, Some(&mut fake)).unwrap();
            assert_eq!(fake.attached.len(), 1);
            assert_eq!(fake.attached[0].program, expected);
            assert_eq!(fake.attached[0].arguments, arguments);
        }
    }

    #[test]
    fn trusted_login_shell_is_exact_and_an_explicit_shell_wins() {
        let mut fake = inventory();
        open(Host::Mac, "", Some("/usr/bin/bash"), Some(&mut fake)).unwrap();
        open(Host::Mac, "sh", Some("/bin/bash"), Some(&mut fake)).unwrap();
        assert_eq!(fake.attached[0].program, "/usr/bin/bash");
        assert_eq!(fake.attached[1].program, "/bin/sh");
        assert_eq!(fake.attached[1].arguments, &["-l", "-i"]);
    }

    #[test]
    fn command_strings_and_project_paths_are_not_candidates() {
        for value in [
            "bash -c echo",
            "/bin/sh -i",
            "bash\n",
            "bash\0",
            "/bin/../tmp/bash",
            "./sh",
            "/tmp/example project/zsh",
            "/usr/bin/env",
            "cmd.exe",
        ] {
            let mut fake = inventory();
            let err = open(Host::Linux, value, None, Some(&mut fake)).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert!(fake.checked.is_empty() && fake.attached.is_empty());
            open(Host::Linux, "", Some(value), Some(&mut fake)).unwrap();
            assert_eq!(fake.checked, ["/bin/bash"]);
        }
    }

    #[test]
    fn a_missing_explicit_shell_is_not_replaced() {
        let mut fake = inventory();
        let error = open(Host::Mac, "/usr/bin/zsh", None, Some(&mut fake)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(fake.checked, ["/usr/bin/zsh"]);
        assert!(fake.attached.is_empty());
    }

    #[test]
    fn unusable_default_candidates_allow_a_system_fallback_or_a_clear_error() {
        let mut fake = Fake {
            files: vec!["/bin/sh"],
            ..Fake::default()
        };
        open(Host::Mac, "", Some("/bin/zsh"), Some(&mut fake)).unwrap();
        assert_eq!(fake.attached[0].program, "/bin/sh");
        let mut empty = Fake::default();
        let error = open(Host::Linux, "", None, Some(&mut empty)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(empty.attached.is_empty());
    }

    #[test]
    fn no_embedded_terminal_means_no_launch_or_external_window() {
        for host in [Host::Mac, Host::Linux] {
            let error = open::<()>(host, "", None, None).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        }
    }

    #[test]
    fn failure_after_attachment_stops_without_a_second_attempt() {
        let mut fake = inventory();
        fake.fail = true;
        let err = open(Host::Linux, "bash", None, Some(&mut fake)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Other);
        assert_eq!(fake.checked, ["/bin/bash"]);
        assert_eq!(fake.attached.len(), 1);
    }

    #[test]
    fn temporary_copies_and_relative_names_are_not_shell_defaults() {
        let mut fake = Fake {
            files: vec!["/tmp/work/bash", "/private/tmp/demo/zsh", "sh", "./bash"],
            ..Fake::default()
        };
        let result = open(
            Host::Mac,
            "",
            Some("/private/tmp/demo/zsh"),
            Some(&mut fake),
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotFound);
        assert!(fake.attached.is_empty());
        assert!(fake.checked.iter().all(|p| !fake.files.contains(p)));
    }
}
