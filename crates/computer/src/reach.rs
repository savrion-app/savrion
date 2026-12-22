//! Reaching another computer of the user: over SSH with the `ssh` that this computer has, or a Linux of WSL on Windows.
//! `ssh` does the sign-in with the user's own settings. Savrion never sees a key or a password, and never answers for the
//! user whether a computer is the right one.
//!
//! Names of computers and folders are text of somebody else. Two rules keep them from becoming an option or a command:
//! - A name goes to `ssh` only when it has plain letters, and it comes after `--`.
//! - What the shell of the sign-in there reads is always the same line, [`OPEN`]. Everything else goes in through the pipe,
//!   as one line where each word is quoted, and only a plain `sh` reads that.

use std::fmt::Write as _;

/// How to get there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    Ssh(Address),
    /// The name of a Linux in WSL.
    Wsl(String),
}

/// What the user types after `ssh`: a name of their own settings, or `user@host`, and a port when it's another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
}

/// The only line that the shell of the sign-in reads, whichever that is. It has no name in it.
pub const OPEN: &str = r#"exec sh -c 'IFS= read -r line && eval "$line"'"#;
/// The same for WSL, where no shell comes first.
const OPEN_SH: &str = r#"IFS= read -r line && eval "$line""#;

/// Starts a line that is ours. What a shell there prints at its start comes before it, and means nothing.
pub const MARK: &str = "SAVRION ";

fn name(text: &str, more: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || more.contains(c);
    text.len() <= 253 && text.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') && text.chars().all(plain)
}

impl Address {
    /// None: it isn't a name we give to `ssh`. A whole line such as `ssh -p 2222 me@host` is fine too. Anything else that
    /// `ssh` can do belongs in the user's own settings of it.
    pub fn read(text: &str) -> Option<Address> {
        let mut words = text.split_whitespace().peekable();
        words.next_if_eq(&"ssh");
        let (mut at, mut port) = (None, None);
        while let Some(word) = words.next() {
            match word {
                "-p" => port = Some(words.next()?.parse().ok().filter(|p| *p > 0)?),
                _ if at.is_none() => at = Some(word),
                _ => return None,
            }
        }
        let at = at?;
        let (user, host) = at.rsplit_once('@').map_or((None, at), |(u, h)| (Some(u), h));
        // `[::1]:22` is a number with a port. Without the brackets nobody can tell which is which.
        let (host, own) = match host.strip_prefix('[') {
            Some(rest) => {
                let (host, after) = rest.split_once(']')?;
                (host, if after.is_empty() { None } else { Some(after.strip_prefix(':')?) })
            }
            None => host.split_once(':').map_or((host, None), |(h, p)| (h, Some(p))),
        };
        let number = |h: &str| h.contains(':') && h.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
        if !number(host) && !name(host, "._-") {
            return None;
        }
        if let Some(own) = own {
            if port.is_some() {
                return None;
            }
            port = Some(own.parse().ok().filter(|p| *p > 0)?);
        }
        if user.is_some_and(|u| !name(u, "._-")) {
            return None;
        }
        Some(Address { user: user.map(String::from), host: host.into(), port })
    }

    /// As the user would type it.
    pub fn text(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        let mut text = self.user.as_ref().map_or(host.clone(), |u| format!("{u}@{host}"));
        if let Some(port) = self.port {
            let _ = write!(text, ":{port}");
        }
        text
    }
}

/// The name of a Linux in WSL, as Windows lists it.
pub fn is_linux_name(text: &str) -> bool {
    name(text, "._- ") && !text.ends_with(' ')
}

/// What wins over the user's own settings of `ssh`. Without a question, because nobody would see it: then `ssh` says why it
/// can't go on. A computer it doesn't know, or one with another key than before, is refused.
const ASKS_NOTHING: [&str; 13] = [
    "BatchMode=yes",
    "StrictHostKeyChecking=yes",
    "ConnectTimeout=30",
    // So a connection that broke is noticed within a minute.
    "ServerAliveInterval=15",
    "ServerAliveCountMax=4",
    // Nothing of this computer can be used from there.
    "ForwardAgent=no",
    "ForwardX11=no",
    "ClearAllForwardings=yes",
    "PermitLocalCommand=no",
    // Their own command or terminal would take the place of ours.
    "RemoteCommand=none",
    "RequestTTY=no",
    // A connection of ours that others go on with would keep our pipes open.
    "ControlMaster=no",
    // It has to say why it can't get there.
    "LogLevel=INFO",
];

impl Way {
    /// The program that gets there.
    pub fn program(&self) -> Option<std::path::PathBuf> {
        let system = |rest: &str| {
            let top = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
            std::path::Path::new(&top).join("System32").join(rest)
        };
        match self {
            Way::Ssh(_) if cfg!(windows) => crate::find("ssh.exe", [system("OpenSSH")]),
            Way::Ssh(_) => crate::find("ssh", ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"].map(Into::into)),
            Way::Wsl(_) => Some(system("wsl.exe")).filter(|p| cfg!(windows) && p.is_file()),
        }
    }

    /// What that program gets. After it, the first line in the pipe has to be one of [`words`].
    pub fn args(&self) -> Vec<String> {
        let mut all: Vec<String> = vec![];
        match self {
            Way::Ssh(address) => {
                all.push("-T".into());
                for option in ASKS_NOTHING {
                    all.extend(["-o".into(), option.into()]);
                }
                if let Some(port) = address.port {
                    all.extend(["-p".into(), port.to_string()]);
                }
                let at = address.user.as_ref().map_or(address.host.clone(), |u| format!("{u}@{}", address.host));
                all.extend(["--".into(), at, OPEN.into()]);
            }
            Way::Wsl(linux) => {
                all.extend(["--distribution", linux, "--cd", "~", "--exec", "sh", "-c", OPEN_SH].map(String::from));
            }
        }
        all
    }
}

/// One word for `sh`, whatever is in it. None: it has a line end, and then it can't go through the pipe in one line.
pub fn quoted(word: &str) -> Option<String> {
    if word.contains(['\0', '\n', '\r']) {
        return None;
    }
    Some(format!("'{}'", word.replace('\'', r"'\''")))
}

/// Makes the program findable: the shell of a sign-in over SSH often doesn't have the PATH that a terminal there has. The
/// user's own shell is asked for it, and nothing it prints or reads touches our pipe.
const PATH: &str = concat!(
    r#"s=${SHELL:-/bin/sh}; p=$("$s" -lc 'printf "SAVRION-PATH %s\n" "$PATH"' </dev/null 2>/dev/null | "#,
    r#"sed -n 's/^SAVRION-PATH //p' | tail -n 1); PATH=${p:-$PATH}:$HOME/.local/bin:/usr/local/bin:/opt/homebrew/bin:"#,
    r#"$HOME/.npm-global/bin; for d in "$HOME"/.nvm/versions/node/*/bin; do PATH=$PATH:$d; done; export PATH; unset CDPATH; "#,
    // In WSL the programs of Windows are in PATH too, and those would work on the wrong side.
    r#"has() { f=$(command -v "$1" 2>/dev/null) || return 1; case $f in /mnt/*) return 1;; /*) return 0;; esac; return 1; }; "#,
);

/// Goes to a folder there. `~` and `~/x` are in the home folder of that user. Empty: the home folder itself.
fn into(folder: &str) -> Option<String> {
    let to = match folder.strip_prefix('~') {
        _ if folder.is_empty() => r#""$HOME""#.into(),
        Some("") => r#""$HOME""#.into(),
        Some(rest) if rest.starts_with('/') => format!(r#""$HOME"{}"#, quoted(rest)?),
        _ => quoted(folder)?,
    };
    Some(format!("cd -- {to} 2>/dev/null || {{ echo '{MARK}folder'; exit 0; }}; "))
}

/// Starts `program` in `folder`. First comes a line of ours: `go` and the home folder, `none` when it isn't there, or
/// `folder` when that isn't. None: a word has a line end in it.
pub fn run(folder: &str, env: &[(&str, &str)], program: &str, args: &[String]) -> Option<String> {
    let mut line = format!("{PATH}{}", into(folder)?);
    let program = quoted(program)?;
    let _ = write!(line, "has {program} || {{ echo '{MARK}none'; exit 0; }}; ");
    for (key, value) in env {
        let plain = key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let _ = write!(line, "export {key}={}; ", quoted(value).filter(|_| plain)?);
    }
    let _ = write!(line, r#"printf '{MARK}go %s\n' "$HOME"; exec {program}"#);
    for arg in args {
        let _ = write!(line, " {}", quoted(arg)?);
    }
    Some(line)
}

/// Asks what is there. The answer is for [`seen`].
pub fn look(programs: &[&str]) -> Option<String> {
    let mut line = format!(r#"{PATH}printf '{MARK}go %s\n' "$HOME"; printf 'system %s\n' "$(uname -s)"; "#);
    for program in programs {
        let program = quoted(program)?;
        let _ = write!(
            line,
            "if has {program}; then printf '%s %s\\n' {program} \"$({program} --version </dev/null 2>/dev/null | head -n 1)\"; fi; "
        );
    }
    Some(line)
}

/// Lists the folders in a folder. The answer is for [`folders`].
pub fn list(folder: &str) -> Option<String> {
    Some(format!(
        "{}printf '{MARK}go %s\\n' \"$HOME\"; printf '%s\\0' \"$(pwd -P)\"; \
         for d in */; do [ -d \"$d\" ] && printf '%s\\0' \"${{d%/}}\"; done; exit 0",
        into(folder)?
    ))
}

/// What a line of ours says. None: it isn't ours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Says {
    /// It goes on. The home folder there.
    Go(String),
    NoProgram,
    NoFolder,
}

pub fn says(line: &str) -> Option<Says> {
    match line.trim_end_matches('\r').strip_prefix(MARK)? {
        "none" => Some(Says::NoProgram),
        "folder" => Some(Says::NoFolder),
        rest => rest.strip_prefix("go").map(|home| Says::Go(home.trim_start().into())),
    }
}

/// What [`look`] found, after the line of ours: which system, and each program with what it said about its version.
pub fn seen(text: &str) -> (String, Vec<(String, String)>) {
    let mut system = String::new();
    let mut all = vec![];
    for line in text.lines() {
        match line.trim_end().split_once(' ').unwrap_or((line.trim_end(), "")) {
            ("system", s) => system = s.into(),
            ("", _) => {}
            (program, version) => all.push((program.to_string(), version.to_string())),
        }
    }
    (system, all)
}

/// The whole path of the folder, and the names of the folders in it. Hidden ones aren't there.
pub fn folders(text: &str) -> Option<(String, Vec<String>)> {
    let mut all = text.split('\0').filter(|n| !n.is_empty()).map(String::from);
    let here = all.next().filter(|h| h.starts_with('/'))?;
    let mut inside: Vec<String> = all.collect();
    inside.sort_by_key(|n| n.to_lowercase());
    Some((here, inside))
}

/// Why it didn't get there, as far as `ssh` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// This computer never saw that one before, so nobody looked yet whether it's the right one.
    NewKey,
    /// It has another key than before.
    OtherKey,
    /// It wants a key or a password that `ssh` can't give by itself.
    WantsKey,
    /// No computer has that name.
    NoName,
    /// Off, asleep, or on another network.
    NoAnswer,
    /// It answered and then hung up.
    HungUp,
    /// It has no `sh`: Windows, most likely.
    NoShell,
    Unknown,
}

/// Reads what `ssh` complained about. A text of the other side can be in it too, so this only chooses our words and never
/// what is allowed.
pub fn why(complaint: &str) -> Why {
    let has = |all: &[&str]| all.iter().any(|w| complaint.contains(w));
    if has(&["REMOTE HOST IDENTIFICATION HAS CHANGED", "REVOKED HOST KEY"]) {
        Why::OtherKey
    } else if has(&["host key is known for", "Host key verification failed", "authenticity of host"]) {
        Why::NewKey
    } else if has(&["Permission denied (", "Too many authentication failures", "No supported authentication"]) {
        Why::WantsKey
    } else if has(&["Could not resolve hostname"]) {
        Why::NoName
    } else if has(&["timed out", "Connection refused", "No route to host", "Network is unreachable", "Host is down"]) {
        Why::NoAnswer
    } else if has(&[
        "Connection closed by",
        "Connection reset",
        "kex_exchange_identification",
        "Broken pipe",
        "not responding",
    ]) {
        Why::HungUp
    } else if has(&["is not recognized as", "CommandNotFoundException"]) {
        Why::NoShell
    } else {
        Why::Unknown
    }
}

/// The Linuxes of WSL 2 in what `wsl.exe --list --verbose` prints: a line of names, and then `* Ubuntu   Running   2`. The
/// words can be in any language, so only the place counts. The number comes last.
pub fn linuxes(text: &str) -> Vec<String> {
    let one = |line: &str| {
        let line = line.trim().trim_start_matches('*').trim_start();
        let (rest, version) = line.rsplit_once(char::is_whitespace)?;
        // The name ends at the first wide gap. A name itself can have one space.
        let name = rest.split("  ").next()?.trim();
        let fine = version == "2" && is_linux_name(name) && !name.starts_with("docker-desktop");
        fine.then(|| name.to_string())
    };
    text.trim_start_matches('\u{feff}').lines().skip(1).filter_map(one).collect()
}

/// What a program of Windows prints: `wsl.exe` writes two bytes for each letter, unless it's asked not to.
pub fn as_text(bytes: &[u8]) -> String {
    let wide = bytes.len() >= 2 && bytes.len().is_multiple_of(2) && bytes.iter().skip(1).step_by(2).any(|b| *b == 0);
    if !wide {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let letters: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    String::from_utf16_lossy(&letters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    #[test]
    fn only_a_plain_name_reaches_ssh() {
        for (text, clean) in [
            ("studio", "studio"),
            ("  me@studio.local ", "me@studio.local"),
            ("me@10.0.0.4:2222", "me@10.0.0.4:2222"),
            ("ssh -p 2222 me@studio", "me@studio:2222"),
            ("ssh me@studio -p 2222", "me@studio:2222"),
            ("me@[fe80::1]:22", "me@[fe80::1]:22"),
        ] {
            let address = Address::read(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(address.text(), clean);
            assert_eq!(Address::read(&address.text()), Some(address));
        }
        for text in [
            "",
            "ssh",
            "-oProxyCommand=calc",
            "me@-oProxyCommand=calc",
            "-l@studio",
            "ssh -oProxyCommand=calc studio",
            "studio -v",
            "studio;rm",
            "$(id)",
            "`id`",
            "a b",
            "st\u{fc}dio",
            "me@studio:0",
            "me@studio:99999",
            "me@studio:22:22",
            "ssh -p 22 studio:22",
            "a@b@-c",
            "studio\n-v",
            "%h",
            "me@[]",
            "me@[fe80::1]x",
        ] {
            assert_eq!(Address::read(text), None, "{text}");
        }
    }

    #[test]
    fn the_name_comes_after_the_options_and_the_command_never_changes() {
        let way = Way::Ssh(Address::read("me@studio:2222").unwrap());
        let args = way.args();
        let end = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(args[end + 1..], ["me@studio", OPEN]);
        for must in ["BatchMode=yes", "StrictHostKeyChecking=yes", "ForwardAgent=no", "ClearAllForwardings=yes"] {
            assert!(args[..end].iter().any(|a| a == must), "{must}");
        }
        assert!(!args.iter().any(|a| a.contains("accept-new") || a == "StrictHostKeyChecking=no"));
        let args = Way::Wsl("Ubuntu".into()).args();
        assert_eq!(args[..2], ["--distribution", "Ubuntu"]);
        assert_eq!(args.last().unwrap(), OPEN_SH);
    }

    #[test]
    fn a_line_end_never_goes_in_the_pipe() {
        assert_eq!(quoted("it's $HOME `x`").unwrap(), r"'it'\''s $HOME `x`'");
        for bad in ["a\nb", "a\rb", "a\0b"] {
            assert_eq!(quoted(bad), None);
            assert_eq!(run(bad, &[], "claude", &[]), None);
            assert_eq!(run("/x", &[("A", bad)], "claude", &[]), None);
            assert_eq!(run("/x", &[], "claude", &[bad.into()]), None);
            assert_eq!(list(bad), None);
        }
        assert_eq!(run("/x", &[("A;id", "1")], "claude", &[]), None);
    }

    /// Never the name of a real agent: the PATH of the computer that runs the tests counts too, and then that one starts.
    const PRETEND: &str = "savrion-pretend";

    /// Runs a line as the other side would, with `home` as the whole world. None: this computer has no `sh`.
    fn there(home: &std::path::Path, line: &str, rest: &str) -> Option<String> {
        for real in ["claude", "codex"] {
            assert!(!line.contains(&format!("'{real}'")), "a test never starts a real agent");
        }
        let mut c = Command::new("sh");
        c.args(["-c", OPEN_SH]).env("HOME", home).env("SHELL", "/bin/sh");
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        let mut child = c.spawn().ok()?;
        child.stdin.take()?.write_all(format!("{line}\n{rest}").as_bytes()).ok()?;
        let out = child.wait_with_output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn world(name: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("savrion-reach-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".local/bin")).unwrap();
        home
    }

    fn put(home: &std::path::Path, program: &str, text: &str) {
        let file = home.join(".local/bin").join(program);
        std::fs::write(&file, text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn odd_names_arrive_whole_and_run_nothing() {
        let home = world("odd");
        // Windows doesn't take a backslash in a name.
        let folder = "it's; touch gone $(touch gone) `touch gone` -x";
        let odd = r"it's; touch gone $(touch gone) `touch gone` \ -x \n";
        std::fs::create_dir_all(home.join(folder)).unwrap();
        put(
            &home,
            PRETEND,
            "#!/bin/sh\nfor a in \"$@\"; do printf '[%s]\\n' \"$a\"; done\nprintf 'env %s\\n' \"$ODD\"\ncat\n",
        );
        let args = ["-p".to_string(), odd.into(), "--x={\"a\":\"$b\"}".into(), String::new()];
        let line = run(&format!("~/{folder}"), &[("ODD", odd)], PRETEND, &args).unwrap();
        let Some(said) = there(&home, &line, "the first message\nthe second\n") else { return };
        let mut lines = said.lines();
        assert!(matches!(says(lines.next().unwrap()), Some(Says::Go(h)) if !h.is_empty()), "{said}");
        let rest: Vec<&str> = lines.collect();
        let want = [
            "[-p]",
            &format!("[{odd}]"),
            "[--x={\"a\":\"$b\"}]",
            "[]",
            &format!("env {odd}"),
            "the first message",
            "the second",
        ];
        assert_eq!(rest, want);
        let left = |at: &std::path::Path| at.join("gone").exists();
        assert!(!left(&home) && !left(&home.join(folder)));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn it_says_what_is_missing_and_what_is_there() {
        let home = world("look");
        let Some(said) = there(&home, &run("/surely/not/there", &[], PRETEND, &[]).unwrap(), "") else { return };
        assert_eq!(says(said.trim_end()), Some(Says::NoFolder));
        let said = there(&home, &run("", &[], "surely-not-there", &[]).unwrap(), "").unwrap();
        assert_eq!(says(said.trim_end()), Some(Says::NoProgram));

        put(&home, PRETEND, "#!/bin/sh\necho '2.1.350 (Pretend)'\n");
        let said = there(&home, &look(&[PRETEND, "surely-not-there"]).unwrap(), "").unwrap();
        let (first, rest) = said.split_once('\n').unwrap();
        assert!(matches!(says(first), Some(Says::Go(_))));
        let (system, all) = seen(rest);
        assert!(!system.is_empty());
        assert_eq!(all, [(PRETEND.to_string(), "2.1.350 (Pretend)".to_string())]);

        for name in ["b", "A one", "it's"] {
            std::fs::create_dir_all(home.join("work").join(name)).unwrap();
        }
        std::fs::write(home.join("work/file"), "").unwrap();
        let said = there(&home, &list("~/work").unwrap(), "").unwrap();
        let (here, all) = folders(said.split_once('\n').unwrap().1).unwrap();
        assert!(here.ends_with("/work"), "{here}");
        assert_eq!(all, ["A one", "b", "it's"]);
        let said = there(&home, &list("~/work/b").unwrap(), "").unwrap();
        assert_eq!(folders(said.split_once('\n').unwrap().1).unwrap().1, Vec::<String>::new());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn what_ssh_says_becomes_a_reason() {
        for (said, reason) in [
            (
                "No ED25519 host key is known for studio and you have requested strict checking.\r\nHost key verification failed.",
                Why::NewKey,
            ),
            (
                "@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\nHost key verification failed.",
                Why::OtherKey,
            ),
            ("me@studio: Permission denied (publickey,password).", Why::WantsKey),
            ("ssh: Could not resolve hostname studio: No such host is known.", Why::NoName),
            ("ssh: connect to host studio port 22: Connection timed out", Why::NoAnswer),
            ("ssh: connect to host studio port 22: Connection refused", Why::NoAnswer),
            ("Connection closed by 10.0.0.4 port 22", Why::HungUp),
            ("'exec' is not recognized as an internal or external command,", Why::NoShell),
            ("Timeout, server studio not responding.", Why::HungUp),
            ("", Why::Unknown),
        ] {
            assert_eq!(why(said), reason, "{said}");
        }
    }

    #[test]
    fn the_linuxes_are_found_in_every_language() {
        let list = "  NAAM            STATUS          VERSIE\r\n* Ubuntu          Wordt uitgevoerd         2\r\n  Debian          Gestopt         1\r\n  docker-desktop    Running    2\r\n  My Linux  Stopped  2\r\n";
        assert_eq!(linuxes(list), ["Ubuntu", "My Linux"]);
        let wide: Vec<u8> = list.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(as_text(&wide), list);
        assert_eq!(as_text(list.as_bytes()), list);
        assert!(linuxes("There is no distribution installed.").is_empty());
        assert!(!is_linux_name("-x") && !is_linux_name("a;b") && !is_linux_name(""));
    }
}
