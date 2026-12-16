//! Windows updates use the signed list attached to the latest GitHub release.

/// The folder with the list and the setup programs, with `/` at the end. On GitHub:
/// `https://github.com/<owner>/<repository>/releases/latest/download/`
const RELEASES: &str = "https://github.com/savrion-app/savrion/releases/latest/download/";
/// The public half of every key that may sign a new version, as `node packaging/release.mjs key` prints it. Two at once only
/// while one takes over from the other.
const KEYS: &[&str] = &[
    "20a426e4cae15747d32d6e1c4aa6a00cb0c5d7bda60b4605ef152925721c856192d57911afe1bc5e414a97ab1ccbbf2f8b1d604ab9c3807eb558141da73e5399",
];
/// The list, next to the setup programs. Another system gets a list of its own.
pub const LIST: &str = "windows-x64.txt";

#[derive(Clone)]
pub struct Source {
    pub at: String,
    pub keys: Vec<String>,
    /// How often it looks if there is something to do.
    pub every: std::time::Duration,
}

/// None: there is nothing to look at.
pub fn source() -> Option<Source> {
    let usual = || {
        (!RELEASES.is_empty() && !KEYS.is_empty()).then(|| Source {
            at: RELEASES.into(),
            keys: KEYS.iter().map(|k| k.to_string()).collect(),
            every: std::time::Duration::from_secs(60),
        })
    };
    if cfg!(windows) {
        tests().or_else(usual)
    } else {
        None
    }
}

/// `SAVRION_UPDATES` is `<address> <key> <milliseconds>`. Only in a test, so with its own data and its window out of sight, and
/// only from this computer itself.
fn tests() -> Option<Source> {
    let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    (set("SAVRION_DATA").is_some() && set("SAVRION_POS").is_some()).then_some(())?;
    let all = set("SAVRION_UPDATES")?;
    let mut parts = all.split(' ');
    let (at, key) = (parts.next()?, parts.next()?);
    at.starts_with("http://127.0.0.1:").then(|| Source {
        at: at.into(),
        keys: vec![key.into()],
        every: std::time::Duration::from_millis(
            parts.next().and_then(|n| n.parse().ok()).unwrap_or(1000),
        ),
    })
}
