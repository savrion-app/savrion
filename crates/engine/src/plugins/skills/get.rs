//! Gets the files of a skill from the place that the user named: a public project on GitHub, the address of one `SKILL.md`, or a
//! folder on this computer. Only reads. Everything it gets is data from a stranger: names of files are checked before they are
//! used, links aren't followed, and nothing is started but `curl`, with addresses that were put together here.

use super::super::read;
use crate::problem;
use protocol::{Problem, SkillFrom};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

type Is<T> = Result<T, Problem>;

/// The same as in `catalogue/refresh.mjs`. More than this isn't a skill anymore, and nobody could look at it.
pub const FILES: usize = 400;
pub const BYTES: u64 = 15 << 20;
pub const ONE: u64 = 5 << 20;
/// What GitHub tells about a whole project can be long.
const LIST: u64 = 40 << 20;
const CHOICES: usize = 100;

const WHAT: &str =
    "Paste the page of a skill on GitHub or skills.sh, or the address of its SKILL.md.";

fn no<T>(text: &str) -> Is<T> {
    Err(problem(text, None))
}

// ---------- where it is

#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    /// `named`: the skill with this name, wherever it is in there.
    GitHub {
        repo: String,
        rev: Option<String>,
        path: String,
        named: Option<String>,
    },
    /// Only this one file.
    File { url: String, host: String },
}

/// Only reads the text.
pub fn link(text: &str) -> Is<Link> {
    let text = text.trim().trim_start_matches("$ ").trim();
    if text.len() > 2000 {
        return no("This is too long for an address.");
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    // `npx skills add owner/repo --skill name`, as the pages of skills say it. Nothing of that line runs.
    if words.len() > 1 {
        let at = words.iter().position(|w| *w == "add");
        let tool = words
            .iter()
            .any(|w| *w == "skills" || w.starts_with("skills@"));
        let Some(from) = at.filter(|_| tool).and_then(|i| words.get(i + 1)) else {
            return no(WHAT);
        };
        let of = |name: &str| {
            words
                .iter()
                .position(|w| *w == name)
                .and_then(|i| words.get(i + 1))
        };
        let wanted = of("--skill")
            .or_else(|| of("-s"))
            .map(|w| w.trim_matches(['"', '\'']).to_string());
        return Ok(match link(from.trim_matches(['"', '\'']))? {
            Link::GitHub {
                repo,
                rev,
                path,
                named,
            } => Link::GitHub {
                repo,
                rev,
                path,
                named: wanted.or(named),
            },
            file => file,
        });
    }
    if text.starts_with("http://") {
        return no("Savrion only gets skills from an address that begins with https.");
    }
    let Some(rest) = text.strip_prefix("https://") else {
        // `owner/repo`
        let parts: Vec<&str> = text.split('/').collect();
        return match parts[..] {
            [owner, repo] if is_owner(owner) && is_repo(repo) => {
                Ok(git_hub(owner, repo, None, String::new(), None))
            }
            _ => no(WHAT),
        };
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_lowercase();
    let mut parts = vec![];
    for part in path.split('/').filter(|p| !p.is_empty()) {
        parts.push(decoded(part).filter(|p| is_part(p)).ok_or_else(|| {
            problem(
                "There is something strange in this address, so it isn’t used.",
                None,
            )
        })?);
    }
    let words: Vec<&str> = parts.iter().map(String::as_str).collect();
    match (host.trim_start_matches("www."), &words[..]) {
        ("github.com", [owner, repo, rest @ ..]) => {
            let repo = repo.trim_end_matches(".git");
            if !is_owner(owner) || !is_repo(repo) {
                return no(WHAT);
            }
            match rest {
                [] => Ok(git_hub(owner, repo, None, String::new(), None)),
                ["tree", rev, path @ ..] if is_rev(rev) => {
                    Ok(git_hub(owner, repo, Some(*rev), path.join("/"), None))
                }
                ["blob", rev, path @ .., "SKILL.md"] if is_rev(rev) => {
                    Ok(git_hub(owner, repo, Some(*rev), path.join("/"), None))
                }
                _ => no(
                    "This page of GitHub isn’t a skill. Open the folder of the skill there, and copy that address.",
                ),
            }
        }
        ("raw.githubusercontent.com", [owner, repo, rest @ .., "SKILL.md"])
            if is_owner(owner) && is_repo(repo) =>
        {
            let rest = rest.strip_prefix(&["refs", "heads"]).unwrap_or(rest);
            match rest {
                [rev, path @ ..] if is_rev(rev) => {
                    Ok(git_hub(owner, repo, Some(*rev), path.join("/"), None))
                }
                _ => no(WHAT),
            }
        }
        ("skills.sh", [owner, repo]) if is_owner(owner) && is_repo(repo) => {
            Ok(git_hub(owner, repo, None, String::new(), None))
        }
        ("skills.sh", [owner, repo, name]) if is_owner(owner) && is_repo(repo) => {
            Ok(git_hub(owner, repo, None, String::new(), Some(*name)))
        }
        (_, [.., "SKILL.md"]) => {
            // Only a name on the internet: no number, no other port, no sign-in, and nothing inside the user's own network.
            let public = host.contains('.')
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
                && host.rsplit('.').next().is_some_and(|end| {
                    end.len() > 1 && end.chars().all(|c| c.is_ascii_alphabetic())
                        || end_is_puny(&host)
                })
                && ![
                    "local",
                    "localhost",
                    "internal",
                    "lan",
                    "home",
                    "corp",
                    "arpa",
                    "test",
                ]
                .iter()
                .any(|e| host.ends_with(&format!(".{e}")));
            if !public || read::is_here(&host) {
                return no("Savrion only gets skills from a public site.");
            }
            Ok(Link::File {
                url: format!("https://{host}/{}", escaped(&parts.join("/"))),
                host: host.clone(),
            })
        }
        _ => no(WHAT),
    }
}

fn end_is_puny(host: &str) -> bool {
    host.rsplit('.')
        .next()
        .is_some_and(|e| e.starts_with("xn--"))
}

fn git_hub(owner: &str, repo: &str, rev: Option<&str>, path: String, named: Option<&str>) -> Link {
    Link::GitHub {
        repo: format!("{owner}/{repo}"),
        rev: rev.map(Into::into),
        path,
        named: named.map(Into::into),
    }
}

fn is_owner(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
fn is_repo(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}
/// A branch with a `/` in its name can't be told from a folder, so only the first word counts.
fn is_rev(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with(['-', '.'])
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// `%20` in an address. None: it isn't text.
fn decoded(part: &str) -> Option<String> {
    let mut out = vec![];
    let mut bytes = part.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let two = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&two).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}
/// A path as an address has it. `/` stays.
fn escaped(path: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.~/".contains(&b);
    path.bytes()
        .map(|b| {
            if plain(b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A name of a file or folder that means the same on every computer, and stays in its folder.
pub fn is_part(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let device = matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) || stem.len() == 4
        && (stem.starts_with("com") || stem.starts_with("lpt"))
        && stem.ends_with(|c: char| c.is_ascii_digit());
    !name.is_empty()
        && name.len() <= 150
        && !name.chars().all(|c| c == '.')
        && !name.ends_with(['.', ' '])
        && !name.starts_with(' ')
        && !name.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c) || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
        && !device
        && !name.eq_ignore_ascii_case(".git")
}

// ---------- asking the internet

pub struct Ask {
    pub url: String,
    pub accept: Option<&'static str>,
    pub most: u64,
}
pub struct Got {
    pub status: u16,
    pub body: Vec<u8>,
}
/// A test has its own, so that no test needs the internet.
pub type Net<'a> = &'a dyn Fn(&[Ask]) -> Is<Vec<Got>>;

/// With the `curl` that Windows, macOS and most Linuxes have. It gets no settings of the user, follows no other address, and
/// takes nothing that isn't https.
pub fn curl(asks: &[Ask]) -> Is<Vec<Got>> {
    let to = tempfile::tempdir().map_err(crate::engine::disk)?;
    let mut settings = String::new();
    for (i, a) in asks.iter().enumerate() {
        // Those addresses are made here, out of parts that were checked and escaped.
        if !a.url.starts_with("https://") || a.url.contains(['"', '\\', '\n', '\r']) {
            return no(WHAT);
        }
        settings += &format!("url = \"{}\"\noutput = \"{i}\"\n", a.url);
    }
    let windows =
        std::env::var_os("SystemRoot").map(|r| Path::new(&r).join("System32").join("curl.exe"));
    let program = windows
        .filter(|_| cfg!(windows))
        .unwrap_or_else(|| "curl".into());
    let mut c = crate::hidden::command(program);
    // `-q` has to be the first.
    c.args([
        "-q",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--connect-timeout",
        "15",
        "--max-time",
        "120",
        "--user-agent",
        "Savrion",
        "--parallel",
        "--parallel-max",
        "8",
    ]);
    c.arg("--max-filesize")
        .arg(asks.iter().map(|a| a.most).max().unwrap_or(ONE).to_string());
    if let Some(accept) = asks.iter().find_map(|a| a.accept) {
        c.arg("--header").arg(format!("Accept: {accept}"));
    }
    c.args([
        "--write-out",
        "%{filename_effective} %{http_code}\\n",
        "--config",
        "-",
    ]);
    c.current_dir(to.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| {
        problem(
            "Savrion gets skills with curl, and that isn’t on this computer.",
            Some(e.to_string()),
        )
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        // It can have stopped already, and then its own words say why.
        let _ = stdin.write_all(settings.as_bytes());
    }
    let out = child.wait_with_output().map_err(crate::engine::disk)?;
    let failed = || {
        let why = read::clean(&String::from_utf8_lossy(&out.stderr), 300);
        problem(
            "It couldn’t be read. Is this computer online? If it is, try again in a moment.",
            Some(why),
        )
    };
    // An answer such as "not found" is no failure of curl. A part that is missing, or too much, is.
    if !out.status.success() {
        return Err(failed());
    }
    let said = String::from_utf8_lossy(&out.stdout);
    let status = |i: usize| {
        said.lines()
            .find_map(|l| l.strip_prefix(&format!("{i} "))?.trim().parse::<u16>().ok())
            .filter(|s| *s > 0)
    };
    let mut all = vec![];
    for (i, a) in asks.iter().enumerate() {
        let status = status(i).ok_or_else(failed)?;
        let body = std::fs::read(to.path().join(i.to_string())).unwrap_or_default();
        if body.len() as u64 > a.most {
            return no("It’s bigger than a skill can be, so it wasn’t read.");
        }
        all.push(Got { status, body });
    }
    Ok(all)
}

fn one(net: Net, url: String, accept: Option<&'static str>, most: u64) -> Is<Vec<u8>> {
    let got = net(&[Ask { url, accept, most }])?.into_iter().next();
    let Some(got) = got else { return no(WHAT) };
    fine(got.status)?;
    Ok(got.body)
}
fn fine(status: u16) -> Is<()> {
    match status {
        200 => Ok(()),
        301 | 302 | 307 | 308 => no(
            "It moved to another address. Open its page, and copy the address that you see there.",
        ),
        403 | 429 => no(
            "GitHub doesn’t answer more questions of this computer for now. Try again in an hour.",
        ),
        404 | 422 => no("There is nothing at this address, or it isn’t public."),
        s => Err(problem(
            "The site didn’t give it. Try again later.",
            Some(format!("status {s}")),
        )),
    }
}

// ---------- what is there

#[derive(Debug, Clone)]
pub struct Entry {
    /// From the top of the place, with `/`.
    pub path: String,
    pub size: u64,
    /// A link, or a whole other project inside this one.
    pub link: bool,
}

#[derive(Debug, Clone)]
pub enum At {
    GitHub { repo: String, commit: String },
    File { host: String, body: Vec<u8> },
    Folder(PathBuf),
}

/// A place with the names of everything in it. The files themselves come later, and only those that are needed.
pub struct Place {
    pub at: At,
    pub list: Vec<Entry>,
}

const SHA: &str = "application/vnd.github.sha";
const JSON: &str = "application/vnd.github+json";

/// `commit`: this exact version, when it is known.
pub fn git_hub_place(
    net: Net,
    repo: &str,
    rev: Option<&str>,
    path: &str,
    commit: Option<&str>,
) -> Is<Place> {
    let commit = match commit {
        Some(c) => c.to_string(),
        None => {
            let url = format!(
                "https://api.github.com/repos/{repo}/commits/{}",
                rev.unwrap_or("HEAD")
            );
            String::from_utf8_lossy(&one(net, url, Some(SHA), 1 << 20)?)
                .trim()
                .to_string()
        }
    };
    if commit.len() != 40 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return no("GitHub didn’t say which version this is. Try again later.");
    }
    let tree = |of: &str| -> Is<Value> {
        let url = format!("https://api.github.com/repos/{repo}/git/trees/{of}?recursive=1");
        serde_json::from_slice(&one(net, url, Some(JSON), LIST)?).map_err(|_| {
            problem(
                "GitHub gave something that isn’t a list of files. Try again later.",
                None,
            )
        })
    };
    let mut all = tree(&commit)?;
    let mut before = String::new();
    if all["truncated"] == true {
        if path.is_empty() {
            return no(
                "This project is too big to look through. Open the folder of the skill on GitHub, and copy that address.",
            );
        }
        all = tree(&format!("{commit}:{}", escaped(path)).replace(':', "%3A"))?;
        before = format!("{path}/");
        if all["truncated"] == true {
            return no("This folder is too big for a skill.");
        }
    }
    let mut list = vec![];
    for e in all["tree"].as_array().into_iter().flatten() {
        let Some(name) = e["path"].as_str().filter(|_| e["type"] != "tree") else {
            continue;
        };
        let plain = matches!(e["mode"].as_str(), Some("100644" | "100755"));
        list.push(Entry {
            path: format!("{before}{name}"),
            size: e["size"].as_u64().unwrap_or(0),
            link: !plain,
        });
    }
    Ok(Place {
        at: At::GitHub {
            repo: repo.into(),
            commit,
        },
        list,
    })
}

/// Whether the project itself has this version. GitHub gives a commit of anybody's pull request under the name of the project
/// it was meant for, also when nobody there ever looked at it. `Some`: what the user has to know before the yes.
pub fn doubt(net: Net, repo: &str, rev: &str, commit: &str) -> Option<&'static str> {
    const OTHER: &str =
        "This version isn’t in the main version of this project. Someone else may have made it.";
    const UNSURE: &str = "GitHub didn’t say whether this version is in the main version of this project, so Savrion couldn’t check that. Someone else may have made it.";
    // The second page has no files in it, and the first can have thousands.
    let url =
        format!("https://api.github.com/repos/{repo}/compare/HEAD...{commit}?per_page=1&page=2");
    let got = net(&[Ask {
        url,
        accept: Some(JSON),
        most: 8 << 20,
    }]);
    let got = got.ok().and_then(|g| g.into_iter().next());
    let why = match got.map(|g| (g.status, g.body)) {
        Some((200, body)) => {
            let v: Value = serde_json::from_slice(&body).unwrap_or_default();
            match v["status"].as_str() {
                Some("behind" | "identical") => return None,
                Some("ahead" | "diverged") => OTHER,
                _ => UNSURE,
            }
        }
        // The commit is there, so what isn't is a beginning that both have.
        Some((404, _)) => OTHER,
        _ => UNSURE,
    };
    // Only the project itself makes its tags, and one can stand beside the main version. A whole number is always a commit.
    if rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(why);
    }
    let url = format!("https://api.github.com/repos/{repo}/commits/refs/tags/{rev}");
    let tag = one(net, url, Some(SHA), 1 << 20).ok();
    let is = tag.is_some_and(|t| String::from_utf8_lossy(&t).trim() == commit);
    (!is).then_some(why)
}

pub fn file_place(net: Net, url: &str, host: &str) -> Is<Place> {
    let body = one(net, url.into(), None, 1 << 20)?;
    // A page about it is no skill. Every skill of this kind has its name at the top.
    if !String::from_utf8_lossy(&body)
        .trim_start_matches('\u{feff}')
        .starts_with("---")
    {
        return no("This isn’t a skill: it has no name and description at the top.");
    }
    let list = vec![Entry {
        path: "SKILL.md".into(),
        size: body.len() as u64,
        link: false,
    }];
    Ok(Place {
        at: At::File {
            host: host.into(),
            body,
        },
        list,
    })
}

pub fn folder_place(top: &Path) -> Is<Place> {
    if !top.is_absolute() || !top.is_dir() {
        return no("This folder isn’t there.");
    }
    let (mut list, mut todo) = (vec![], vec![(top.to_path_buf(), String::new(), 0)]);
    while let Some((folder, before, deep)) = todo.pop() {
        for path in read::entries(&folder) {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                return no("There is a file with a name that can’t be read in this folder.");
            };
            let at = format!("{before}{name}");
            if read::is_link(&path) {
                list.push(Entry {
                    path: at,
                    size: 0,
                    link: true,
                });
            } else if path.is_dir() {
                if deep < 12 && !matches!(name, ".git" | "node_modules" | "target") {
                    todo.push((path, format!("{at}/"), deep + 1));
                }
            } else {
                let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                list.push(Entry {
                    path: at,
                    size,
                    link: false,
                });
            }
            if list.len() + todo.len() > 20_000 {
                return no(
                    "This folder has too much in it. Choose the folder of the skill itself.",
                );
            }
        }
    }
    Ok(Place {
        at: At::Folder(top.into()),
        list,
    })
}

impl Place {
    pub fn has(&self, path: &str) -> Option<&Entry> {
        self.list.iter().find(|e| e.path == path)
    }

    /// The files at these paths, in the same order.
    pub fn read(&self, net: Net, paths: &[&str]) -> Is<Vec<Vec<u8>>> {
        if paths.is_empty() {
            return Ok(vec![]);
        }
        match &self.at {
            At::File { body, .. } => Ok(paths.iter().map(|_| body.clone()).collect()),
            At::Folder(top) => paths
                .iter()
                .map(|p| {
                    let bytes = std::fs::read(top.join(p)).map_err(|e| {
                        problem(
                            "One of its files can’t be read.",
                            Some(e.kind().to_string()),
                        )
                    })?;
                    if bytes.len() as u64 > ONE {
                        no("One of its files is too big.")
                    } else {
                        Ok(bytes)
                    }
                })
                .collect(),
            At::GitHub { repo, commit } => {
                let ask = |p: &&str| Ask {
                    url: format!(
                        "https://raw.githubusercontent.com/{repo}/{commit}/{}",
                        escaped(p)
                    ),
                    accept: None,
                    most: ONE,
                };
                let got = net(&paths.iter().map(ask).collect::<Vec<_>>())?;
                let mut all = vec![];
                for (path, g) in paths.iter().zip(got) {
                    fine(g.status)?;
                    // Half a file would be another skill than the one its maker wrote.
                    if self
                        .has(path)
                        .is_some_and(|e| e.size != g.body.len() as u64)
                    {
                        return no("It didn’t come in whole. Try again.");
                    }
                    all.push(g.body);
                }
                if all.len() == paths.len() {
                    Ok(all)
                } else {
                    no("It didn’t come in whole. Try again.")
                }
            }
        }
    }

    /// Where to look for a part of it.
    pub fn deeper(&self, path: &str) -> SkillFrom {
        match &self.at {
            At::GitHub { repo, commit } => SkillFrom::Link {
                text: format!("https://github.com/{repo}/tree/{commit}/{}", escaped(path)),
            },
            At::Folder(top) => SkillFrom::Folder {
                path: top.join(path).to_string_lossy().into_owned(),
            },
            At::File { .. } => SkillFrom::Link {
                text: String::new(),
            },
        }
    }
}

// ---------- which of it is a skill

#[derive(Debug, PartialEq)]
pub enum Kind {
    /// The folders of its skills. `plugin`: they belong together, and that is where the plugin is.
    Skills {
        dirs: Vec<String>,
        plugin: Option<String>,
    },
    Several(Vec<String>),
}

/// Looks only at the names.
pub fn which(place: &Place, path: &str, named: Option<&str>) -> Is<Kind> {
    let join = |name: &str| {
        if path.is_empty() {
            name.to_string()
        } else {
            format!("{path}/{name}")
        }
    };
    if place.has(&join("SKILL.md")).is_some() && named.is_none() {
        return Ok(Kind::Skills {
            dirs: vec![path.into()],
            plugin: None,
        });
    }
    let start = if path.is_empty() {
        String::new()
    } else {
        format!("{path}/")
    };
    let all: Vec<&str> = place
        .list
        .iter()
        .filter(|e| e.path.starts_with(&start))
        .filter_map(|e| {
            e.path
                .strip_suffix("SKILL.md")
                .filter(|d| d.is_empty() || d.ends_with('/'))
                .map(|d| d.trim_end_matches('/'))
        })
        .filter(|d| d.len() >= path.len())
        .collect();
    // One inside another is a part of that one. The same skills are often there again for other programs, in hidden folders.
    let inner = |d: &str| {
        all.iter()
            .any(|o| *o != d && (o.is_empty() || d.starts_with(&format!("{o}/"))))
    };
    let hidden = |d: &str| {
        d.strip_prefix(&start)
            .unwrap_or(d)
            .split('/')
            .any(|p| p.starts_with('.'))
    };
    let mut dirs: Vec<&str> = all.iter().copied().filter(|d| !inner(d)).collect();
    if dirs.iter().any(|d| !hidden(d)) {
        dirs.retain(|d| !hidden(d));
    }
    dirs.sort_unstable();
    dirs.dedup();
    let last = |d: &str| d.rsplit('/').next().unwrap_or(d).to_string();
    if let Some(name) = named {
        let mine: Vec<&str> = all
            .iter()
            .copied()
            .filter(|d| last(d) == name && !hidden(d))
            .collect();
        if let [one] = mine[..] {
            return Ok(Kind::Skills {
                dirs: vec![one.into()],
                plugin: None,
            });
        }
    }
    let plugin = [".claude-plugin/plugin.json", ".codex-plugin/plugin.json"]
        .iter()
        .any(|f| place.has(&join(f)).is_some());
    match dirs.len() {
        0 if plugin => no(
            "This plugin has no skills in it. Savrion can only take over the skills of a plugin. Add the plugin in Claude Code or Codex itself.",
        ),
        0 => no(
            "There is no skill here. A skill is a folder with a SKILL.md in it. For an MCP server, paste the command or the address that its page gives.",
        ),
        _ if plugin => Ok(Kind::Skills {
            dirs: dirs.into_iter().map(Into::into).collect(),
            plugin: Some(path.into()),
        }),
        1 => Ok(Kind::Skills {
            dirs: vec![dirs[0].into()],
            plugin: None,
        }),
        _ => {
            dirs.sort_by_key(|d| last(d));
            Ok(Kind::Several(
                dirs.into_iter().take(CHOICES).map(Into::into).collect(),
            ))
        }
    }
}
