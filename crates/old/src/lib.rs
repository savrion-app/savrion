//! Chats that Claude Code and Codex saved themselves. Only reads: nothing here can write, start a program or ask anyone.
//!
//! Their files aren't made for us and change with every version. So what isn't known is left out, a broken line costs only
//! that line, and nothing in a file is ever more than text to show.

mod claude;
mod codex;
mod text;

use protocol::{AgentKind, Body};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub use claude::{Tasks, tasks, todo};
pub use text::millis;

/// Where the two keep their chats. None: not there, or not to be looked at.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
}

/// One chat, as far as its first and last lines tell.
#[derive(Clone, Debug)]
pub struct Found {
    pub agent: AgentKind,
    /// What its own program calls it. Only letters, digits and `-`.
    pub session: String,
    pub file: PathBuf,
    /// The folder it worked in.
    pub cwd: String,
    /// A name that the user or the program gave it, or its first message.
    pub title: String,
    /// Making the title shortened or otherwise changed the source text.
    pub(crate) title_changed: bool,
    /// In milliseconds since 1970.
    pub began: u64,
    pub last: u64,
    pub size: u64,
    pub modified: u64,
    /// Claude: the first line of the chat. Copies of a chat have the same one.
    pub(crate) root: Option<String>,
    /// Claude: the last line that could be read.
    pub(crate) leaf: Option<String>,
}

/// Mask before shortening, without keeping whole first messages for thousands of chats.
/// Only look again at a changed title in a project that has values to hide.
pub struct Titles<'a> {
    places: &'a Places,
    names: OnceCell<HashMap<String, String>>,
}

impl<'a> Titles<'a> {
    pub fn new(places: &'a Places) -> Self {
        Self { places, names: OnceCell::new() }
    }

    pub fn masked(&self, chat: &Found, hide: impl FnOnce(&str) -> String) -> String {
        if !chat.title_changed {
            return text::title(&hide(&chat.title));
        }
        let show = |source: &str| text::title(&hide(source));
        let head = match chat.agent {
            AgentKind::Codex => {
                let names =
                    self.names.get_or_init(|| self.places.codex.as_deref().map(codex::names).unwrap_or_default());
                codex::head(&chat.file, names, show)
            }
            _ => claude::head(&chat.file, show),
        };
        match head {
            Head::Chat(c) if c.session == chat.session && c.cwd == chat.cwd => c.title,
            // The chat disappeared or changed between listing and import. A prefix isn't safe.
            _ => "Imported chat".into(),
        }
    }
}

/// Files that don't come along, by why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skipped {
    /// Savrion made them: they are here already.
    pub ours: u32,
    /// Nothing was said in them.
    pub empty: u32,
    /// The work of a subagent, which belongs to another chat.
    pub helpers: u32,
    /// The same chat, saved twice.
    pub doubles: u32,
    /// Nobody can read them.
    pub broken: u32,
}

pub(crate) enum Head {
    Chat(Box<Found>),
    Ours,
    Empty,
    Helper,
    Broken,
}

#[derive(Clone, Debug, Default)]
pub struct Listed {
    /// The newest first.
    pub chats: Vec<Found>,
    pub skipped: Skipped,
}

/// Every chat there is, from the beginning and the end of each file.
pub fn list(places: &Places) -> Listed {
    let mut files: Vec<(AgentKind, PathBuf)> = vec![];
    if let Some(p) = &places.claude {
        files.extend(claude::files(p).into_iter().map(|f| (AgentKind::Claude, f)));
    }
    let mut names = Default::default();
    if let Some(p) = &places.codex {
        files.extend(codex::files(p).into_iter().map(|f| (AgentKind::Codex, f)));
        names = codex::names(p);
    }
    heads(files, &names)
}

/// The chats of one program that changed after this moment, in milliseconds. `home`: the folder where it keeps them.
pub fn since(agent: AgentKind, home: &Path, at: u64) -> Vec<Found> {
    let all = match agent {
        AgentKind::Codex => codex::files(home),
        _ => claude::files(home),
    };
    let new = |f: &PathBuf| stamp(f).is_some_and(|s| s.1 >= at);
    let files = all.into_iter().filter(new).map(|f| (agent, f)).collect();
    let mut chats = heads(files, &HashMap::new()).chats;
    chats.retain(|c| c.last >= at);
    chats
}

fn heads(files: Vec<(AgentKind, PathBuf)>, names: &HashMap<String, String>) -> Listed {
    // Most of the time goes to opening files, and a virus scanner looks at each of them. More than one at a time helps.
    let many = std::thread::available_parallelism().map_or(4, usize::from).clamp(2, 8);
    let heads: Vec<Head> = std::thread::scope(|s| {
        let part = files.len().div_ceil(many).max(1);
        let all: Vec<_> = files
            .chunks(part)
            .map(|files| {
                s.spawn(move || {
                    let head = |(agent, file): &(AgentKind, PathBuf)| match agent {
                        AgentKind::Codex => codex::head(file, names, text::title),
                        _ => claude::head(file, text::title),
                    };
                    files.iter().map(head).collect::<Vec<_>>()
                })
            })
            .collect();
        all.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    });
    let mut listed = Listed::default();
    for h in heads {
        match h {
            Head::Chat(c) => listed.chats.push(*c),
            Head::Ours => listed.skipped.ours += 1,
            Head::Empty => listed.skipped.empty += 1,
            Head::Helper => listed.skipped.helpers += 1,
            Head::Broken => listed.skipped.broken += 1,
        }
    }
    listed.chats.sort_by(|a, b| b.last.cmp(&a.last).then(b.size.cmp(&a.size)));
    let before = listed.chats.len();
    once(&mut listed.chats);
    listed.skipped.doubles = (before - listed.chats.len()) as u32;
    listed
}

/// The same chat stands in two files when its folder moved, when it was put in an archive, and when an older Claude went on
/// with it. The one that has everything stays.
fn once(chats: &mut Vec<Found>) {
    use std::collections::HashSet;
    let mut seen: HashMap<(bool, String), u64> = HashMap::new();
    for c in chats.iter() {
        let most = seen.entry((c.agent == AgentKind::Claude, c.session.clone())).or_default();
        *most = (*most).max(c.size);
    }
    chats.retain(|c| {
        let key = (c.agent == AgentKind::Claude, c.session.clone());
        let keep = seen.get(&key) == Some(&c.size);
        if keep {
            // Two of exactly the same size: only the first.
            seen.insert(key, u64::MAX);
        }
        keep
    });
    let mut roots: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, c) in chats.iter().enumerate() {
        if let Some(r) = &c.root {
            roots.entry(r).or_default().push(i);
        }
    }
    let mut gone = HashSet::new();
    for same in roots.values().filter(|s| s.len() > 1) {
        for &a in same {
            let leaf = chats[a].leaf.as_deref().unwrap_or_default();
            let inside = |&&b: &&usize| {
                // Two with the same end: the later one in the list goes.
                a != b && !gone.contains(&b) && !leaf.is_empty() && text::has(&chats[b].file, leaf)
            };
            if same.iter().any(|b| inside(&b)) {
                gone.insert(a);
            }
        }
    }
    let mut i = 0;
    chats.retain(|_| {
        i += 1;
        !gone.contains(&(i - 1))
    });
}

/// A picture of a message: its name and what it holds in base64. Gives the path where it was saved.
pub type Keep<'a> = &'a mut dyn FnMut(&str, &str) -> Option<String>;
/// Larger pictures stay behind: what was said is what matters, and thousands of them would fill the disk.
pub const PICTURE: usize = 2 * 1024 * 1024;

/// One thing that happened, with its moment in milliseconds. The outputs of steps are whole.
pub struct Line {
    pub at: u64,
    pub turn: u32,
    pub body: Body,
}

#[derive(Default)]
pub struct Chat {
    pub lines: Vec<Line>,
    /// Lines that nobody can read.
    pub broken: u32,
    /// Pictures that were too large or of a kind that isn't shown.
    pub pictures: u32,
}

/// The whole chat. `cwd`: paths inside it are shown from there.
pub fn read(agent: AgentKind, file: &Path, cwd: &str, keep: Keep) -> std::io::Result<Chat> {
    match agent {
        AgentKind::Codex => codex::read(file, cwd, keep),
        _ => claude::read(file, cwd, keep),
    }
}

/// What came in a chat after a place in its file.
#[derive(Default)]
pub struct Later {
    pub chat: Chat,
    /// The next piece begins at this place. A turn that isn't over yet comes with that one.
    pub upto: u64,
    /// The user went back over there, to before the place where this piece begins.
    pub back: bool,
}

/// `from`: a place in the file that `Later::upto` or its size gave. `whole`: also a turn that isn't over, because nobody writes
/// in it anymore. `name`: goes in front of the number of each line.
pub fn later(
    agent: AgentKind,
    file: &Path,
    cwd: &str,
    (from, whole): (u64, bool),
    name: &str,
    keep: Keep,
) -> std::io::Result<Later> {
    match agent {
        AgentKind::Codex => codex::later(file, cwd, (from, whole), name, keep),
        _ => claude::later(file, cwd, (from, whole), name, keep),
    }
}

/// The file of a chat in the folder where its program keeps them. Someone can have made a copy: the newest counts.
pub fn file_of(agent: AgentKind, home: &Path, session: &str) -> Option<PathBuf> {
    if !text::is_session(session) {
        return None;
    }
    let all = match agent {
        AgentKind::Codex => codex::files(home),
        _ => claude::files(home),
    };
    let its = |f: &PathBuf| {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        match agent {
            AgentKind::Codex => name.ends_with(&format!("-{session}.jsonl")),
            _ => *name == *format!("{session}.jsonl"),
        }
    };
    all.into_iter().filter(its).max_by_key(|f| stamp(f).map(|s| s.1))
}

/// Every message of the user in this file of Claude, in order. None: it can't be read.
pub fn told_claude(file: &Path) -> Option<Vec<String>> {
    claude::told(file).ok()
}

/// The same for a chat in this folder of Codex. None: also when that chat isn't there.
pub fn told_codex(codex: &Path, session: &str) -> Option<Vec<String>> {
    let file = text::is_session(session).then(|| codex::file_of(codex, session))??;
    codex::told(&file).ok()
}

/// The size and the moment of the last change.
pub fn stamp(file: &Path) -> Option<(u64, u64)> {
    let m = fs::metadata(file).ok().filter(|m| m.is_file())?;
    let at = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((m.len(), at.as_millis() as u64))
}
