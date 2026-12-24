//! Which files and folders a command clearly deletes, before it runs. Without a question nobody looks at them anymore, so
//! what nobody could bring back is moved aside first.
//!
//! The command is walked through as its shell would: folders, names in variables, loops, and what `find` finds. A name that
//! is only known while it runs makes an entry in `unread`: nothing is guessed, because moving the wrong file is as bad as
//! losing the right one. The agent then writes that one out. For the same reason a delete gets `waits` when something before
//! it still needs the file, or decides whether it goes at all. After `npm test &&` it doesn't: that normally works. A
//! program or script that deletes by itself can't be seen from here at all.

use super::Shell;
use super::names::{
    HOLE, MANY, TOP, braces, brackets, cmd_pieces, cmd_words, from_top, join, like, parted,
    straight, whole,
};
use super::parts::{Join, List, Node, Part, Words, parts, plain};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[path = "finds.rs"]
pub mod finds;
#[path = "power.rs"]
mod power;
#[path = "said.rs"]
mod said;

use finds::{Does, Rule};

/// What the reader asks about the computer. Names are from the folder of the task, or whole, and never on a network: asking
/// for one alone can give away the user's Windows sign in.
pub trait World {
    /// Whether it's a folder. None: there is nothing with this name.
    fn folder(&self, path: &str) -> Option<bool>;
    /// One of the variables of the computer, such as `TEMP`.
    fn env(&self, name: &str) -> Option<String>;
    /// The top of the project of Git that this folder is in.
    fn top(&self, path: &str) -> Option<String>;
    /// Where it really is, when a link leads there. None: it's where its name says.
    fn real(&self, _path: &str) -> Option<String> {
        None
    }
    /// The names that fit this pattern now.
    fn fits(&self, _pattern: &str) -> Vec<String> {
        vec![]
    }
    /// What this finds now.
    fn finds(&self, _find: &Find) -> Vec<String> {
        vec![]
    }
}

/// The computer itself, with the folder of the task.
pub struct Here<'a>(pub &'a Path);

impl Here<'_> {
    fn at(&self, path: &str) -> PathBuf {
        match (path.strip_prefix('~'), std::env::home_dir()) {
            (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
            _ => self.0.join(path),
        }
    }

    /// From the folder of the task, when they're in it.
    fn short(&self, all: Vec<PathBuf>) -> Vec<String> {
        let one = |p: PathBuf| {
            let short = p.strip_prefix(self.0).unwrap_or(&p);
            short.to_string_lossy().into_owned()
        };
        all.into_iter().map(one).collect()
    }
}

impl World for Here<'_> {
    fn folder(&self, path: &str) -> Option<bool> {
        let at = self.at(path);
        at.symlink_metadata().ok().map(|_| at.is_dir())
    }

    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }

    fn top(&self, path: &str) -> Option<String> {
        let at = self.at(path);
        let top = at.ancestors().find(|a| a.join(".git").exists())?;
        Some(git::slashes(&top.to_string_lossy()))
    }

    fn real(&self, path: &str) -> Option<String> {
        let at = self.at(path);
        let link = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.is_symlink());
        if !at.ancestors().any(link) {
            return None;
        }
        let real = git::slashes(&at.canonicalize().ok()?.to_string_lossy());
        Some(match real.strip_prefix("//?/UNC/") {
            Some(rest) => format!("//{rest}"),
            None => real.trim_start_matches("//?/").to_string(),
        })
    }

    fn fits(&self, pattern: &str) -> Vec<String> {
        self.short(git::matching(self.0, pattern, false))
    }

    fn finds(&self, find: &Find) -> Vec<String> {
        self.short(super::found::find(self.0, find))
    }
}

/// What `shopt` and `set -f` say about names with a star.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Globs {
    /// Also names that begin with a dot.
    pub dots: bool,
    /// Large letters are the same as small ones.
    pub any_case: bool,
    /// `**` is every folder under it.
    pub deep: bool,
    /// A star is only a star.
    off: bool,
    /// It isn't known how these are now.
    odd: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Del {
    /// From the folder of the task, or a whole path. `*` and `?` are still in it. With a `/` at the end it's what is in there,
    /// also behind a link.
    pub path: String,
    /// Folders too. Without it the command refuses those.
    pub deep: bool,
    /// How PowerShell reads a `*`: also names that begin with a dot, and large letters are the same as small ones.
    pub loose: bool,
    /// Something before it in the command still needs it, or decides whether it goes.
    pub waits: bool,
    /// How Bash reads a `*`.
    pub globs: Globs,
}

/// What `find` or `Get-ChildItem` finds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Find {
    pub root: String,
    /// One of these. Empty: every name.
    pub names: Vec<String>,
    /// In those, large letters are others than small ones.
    pub exact: bool,
    /// Not with a path like these.
    pub not: Vec<String>,
    /// `f` or `d`.
    pub kind: Option<char>,
    pub min: usize,
    pub max: usize,
    pub deep: bool,
    pub waits: bool,
    /// What `find` of Bash asks, and which of the things it does this is about. The names above don't count then.
    pub rule: Option<(Rule, usize)>,
    /// How the command writes `root`.
    pub shown: String,
    /// The root can be a link, and then it's about what is behind that.
    pub through: bool,
    /// Also what is behind every link further on.
    pub follows: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unread {
    /// How it stands in the command, as far as that's known.
    pub text: String,
    /// It can only be in here. None: it can be anywhere.
    pub under: Option<String>,
}

/// A `git clean`. Only Git knows what it deletes.
#[derive(Debug, Clone, PartialEq)]
pub struct Clean {
    /// Where it runs.
    pub folder: String,
    /// Its own words after `clean`.
    pub args: Vec<String>,
    pub waits: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Gone {
    pub paths: Vec<Del>,
    pub finds: Vec<Find>,
    pub cleans: Vec<Clean>,
    /// It deletes something, and we can't tell what.
    pub unread: Vec<Unread>,
}

impl Gone {
    pub fn nothing(&self) -> bool {
        self.paths.is_empty()
            && self.finds.is_empty()
            && self.cleans.is_empty()
            && self.unread.is_empty()
    }

    fn unknown(&mut self, text: &str, under: Option<String>) {
        let text: String = text.replace(TOP, "").trim().chars().take(200).collect();
        let one = Unread { text, under };
        if !self.unread.contains(&one) {
            self.unread.push(one);
        }
    }
}

pub fn gone(command: &str, shell: Shell, folder: &str, world: &dyn World) -> Gone {
    let mut w = Walk {
        world,
        out: Gone::default(),
        used: vec![],
        words: vec![],
        moved: vec![],
        ok: None,
        asks: false,
        end: End::Command,
        steps: 0,
        deep: 0,
        calm: 0,
        single: false,
        forked: false,
        again: false,
        source: mentions(command),
    };
    let mut at = State {
        shell,
        began: None,
        cwd: Some(parted(folder, shell).trim_end_matches('/').to_string()),
        old: None,
        stack: vec![],
        vars: HashMap::new(),
        defs: HashMap::new(),
        traps: vec![],
        piped: None,
        maybe: false,
        skips: false,
        exits: false,
        globs: Globs::default(),
    };
    at.began = at.cwd.clone();
    w.text(command, &mut at);
    w.traps(&mut at);
    w.out.paths.dedup();
    w.out
}

/// `./~` as `~`, where a word begins and nothing else is in that name.
fn home_again(text: &str) -> String {
    let (mut all, mut rest) = (String::new(), text);
    while let Some(n) = rest.find("./~") {
        all += &rest[..n];
        rest = &rest[n + 3..];
        let in_name = |c: char| c.is_alphanumeric() || "./\\_-".contains(c);
        let more = |c: char| c.is_alphanumeric() || "$_-.".contains(c);
        let inside =
            all.chars().next_back().is_some_and(in_name) || rest.chars().next().is_some_and(more);
        all += if inside { "./~" } else { "~" };
    }
    all + rest
}

/// In a command that can't be read: is there a word that deletes?
fn mentions(command: &str) -> bool {
    let low = command.to_lowercase();
    let words = low.split(|c: char| !(c.is_alphanumeric() || "-_.".contains(c)));
    let names = " rm del erase rd rmdir ri remove-item unlink shred rimraf ";
    let mut words = words.filter(|w| !w.is_empty());
    words.any(|w| names.contains(&format!(" {} ", w.trim_end_matches(".exe"))))
        || SAYS.iter().any(|t| low.contains(t))
}

/// And these aren't one word.
const SAYS: [&str; 11] = [
    "git clean",
    "worktree remove",
    ".delete(",
    "::delete(",
    "deletefile(",
    "deletefolder(",
    "deletedirectory(",
    " -delete",
    " --remove-files",
    " --remove-source-files",
    " -sdel",
];

/// More than this is a loop in a loop in a loop.
const STEPS: usize = 20_000;
const DEEP: usize = 12;
/// No name of a file is this long.
const LONG: usize = 40_000;

/// What a variable can hold. With more than one, every one of them has its turn.
#[derive(Debug, Clone, PartialEq)]
enum Val {
    Is(String),
    /// Only in a pipe: all of the text. What gets it cuts it into names.
    Text(String),
    /// Names that Bash puts in the place of this pattern.
    Glob(String),
    /// Made by this very command, such as by `mktemp`. So nothing was there before.
    New,
    Found(Find),
    /// What another command wrote: all the names that these stand for in one text, each on its own line.
    Out(Vec<Val>),
    /// Nobody knows which, but it's a name in the folder where the command is.
    Inside,
    /// The same for this folder.
    Under(String),
}

/// A word as the program gets it.
#[derive(Debug, Clone, Default)]
struct Arg {
    text: String,
    /// Where in `text` something is that nobody knows.
    hole: Option<usize>,
    new: bool,
    found: Option<Find>,
    /// All of it stood between quotes.
    quoted: bool,
    /// A star between quotes: a real star in a name.
    star: bool,
    /// Bash puts the names of files in its place.
    glob: bool,
    /// All that `glob` or `found` stands for is in this one word. So it's only a name when there is just one.
    one: bool,
    /// What isn't known can only be a name in the folder where the command is.
    inside: bool,
    /// What isn't known can only be in here.
    under: Option<String>,
    /// Behind a comma of PowerShell.
    next: bool,
}

impl Arg {
    fn is(text: &str) -> Arg {
        Arg {
            text: text.into(),
            ..Arg::default()
        }
    }

    fn option(&self) -> bool {
        self.text.starts_with('-') && self.hole != Some(0)
    }

    fn known(&self) -> bool {
        self.hole.is_none() && !self.new && self.found.is_none()
    }
}

impl From<Val> for Arg {
    fn from(v: Val) -> Arg {
        match v {
            Val::Is(text) | Val::Text(text) => Arg {
                text,
                ..Arg::default()
            },
            Val::Glob(text) => Arg {
                text,
                glob: true,
                ..Arg::default()
            },
            Val::New => Arg {
                new: true,
                ..Arg::default()
            },
            Val::Found(f) => Arg {
                text: f.root.clone(),
                found: Some(f),
                ..Arg::default()
            },
            Val::Out(mut all) if all.len() == 1 => Arg {
                one: true,
                ..all.remove(0).into()
            },
            Val::Out(_) => Arg {
                text: "names that another command gives".into(),
                hole: Some(0),
                ..Arg::default()
            },
            Val::Inside => Arg {
                text: "a name that another command gives".into(),
                hole: Some(0),
                inside: true,
                ..Arg::default()
            },
            Val::Under(folder) => Arg {
                text: "a name that another command gives".into(),
                hole: Some(0),
                under: Some(folder),
                ..Arg::default()
            },
        }
    }
}

/// What comes through a `|`, or from text in the command.
#[derive(Clone, Default)]
struct Piped {
    vals: Option<Vec<Val>>,
    /// There is a word in it that deletes.
    says: bool,
    /// Whatever it is, it's only names from this folder.
    near: Option<String>,
    /// A text below the line. Bash may still fill in what begins with `$`.
    raw: bool,
}

impl Piped {
    /// None: only known once it runs.
    fn text(&self) -> Option<&str> {
        match self.vals.as_deref() {
            Some([Val::Text(t)]) => Some(t),
            _ => None,
        }
    }

    /// The same, when nothing in it is filled in by Bash.
    fn sure(self) -> Option<Vec<Val>> {
        let filled = self.raw && self.text().is_some_and(|t| t.contains(['$', '`', '\\']));
        self.vals.filter(|_| !filled)
    }
}

/// What the command itself moved.
#[derive(Debug, Clone, PartialEq)]
enum Was {
    Path(String),
    Found(Find),
    /// How it's written, and the folder that it was in.
    Unknown(String, Option<String>),
}

#[derive(Clone)]
struct State {
    shell: Shell,
    /// Where this shell began. Names of .NET count from there, also after `Set-Location`.
    began: Option<String>,
    /// None: nobody knows where it is now.
    cwd: Option<String>,
    old: Option<String>,
    stack: Vec<Option<String>>,
    /// None: it has something that nobody knows.
    vars: HashMap<String, Option<Vec<Val>>>,
    defs: HashMap<String, List>,
    traps: Vec<String>,
    /// What the command before the `|` gives, when there is one.
    piped: Option<Piped>,
    /// Something before it decides whether this part runs.
    maybe: bool,
    /// Maybe this turn of the loop stopped already.
    skips: bool,
    /// `set -e`
    exits: bool,
    globs: Globs,
}

impl State {
    fn power(&self) -> bool {
        self.shell == Shell::PowerShell
    }

    fn waits(&self) -> bool {
        self.maybe || self.skips
    }

    /// After something that may or may not have run.
    fn doubt(&mut self, before: &State) {
        if self.cwd != before.cwd {
            self.cwd = None;
        }
        for (name, value) in &mut self.vars {
            if before.vars.get(name) != Some(value) {
                *value = None;
            }
        }
        self.skips |= before.skips;
        self.exits &= before.exits;
        self.globs.odd |= self.globs != before.globs;
    }

    fn found(&self) -> Option<Vec<Val>> {
        self.piped.clone()?.sure()
    }
}

/// What stopped.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// All of it.
    Command,
    /// With `throw` of PowerShell: all of it, or up to a `catch`.
    Thrown,
    /// This function of PowerShell.
    Call,
    Loop,
    /// One turn of a loop.
    Turn,
}

struct Walk<'a> {
    world: &'a dyn World,
    out: Gone,
    /// The files that earlier parts of the command do something with.
    used: Vec<String>,
    /// Every word that was there, so also the names of what it makes.
    words: Vec<String>,
    /// `mv a b`: to, from.
    moved: Vec<(String, Was)>,
    /// Whether the last command works, as far as anyone can know that now.
    ok: Option<bool>,
    /// Whether that is a question with two good answers, such as `grep -q`.
    asks: bool,
    end: End,
    steps: usize,
    deep: usize,
    /// Something looks at how it ends, so `set -e` doesn't stop there.
    calm: usize,
    /// What runs now gets one file at a time.
    single: bool,
    /// Whether the whole command has a word that deletes.
    source: bool,
    /// It may have stopped halfway, so how it ends isn't known.
    forked: bool,
    /// This text went through another shell first. A `~` in it can be what that one made of `$HOME`.
    again: bool,
}

/// These only say or look at something, so they miss nothing when a file is gone already.
const LOOKS: &str = " [ [[ test ls dir echo printf cd du stat file wc true : set export mkdir touch chmod attrib grep rg \
    date basename dirname realpath readlink cygpath mktemp sleep test-path get-childitem gci get-item gi write-host \
    write-output new-item join-path split-path resolve-path convert-path get-date \
    start-sleep ";
const SCRIPTS: &str = " npm pnpm yarn bun npx cargo make just go dotnet gradle mvn docker ";
/// They answer something with how they end.
const ASKS: &str =
    " [ [[ shopt declare typeset test test-path grep rg cmp diff which command type false ";
/// These don't fail, or not in a way that matters for what comes after them.
const SURE: &str = " echo printf export local readonly set true : sync sleep trap \
    write-host write-output new-item clear-host clear ";
/// Programs that delete what stands behind them.
const DELETES: [&str; 9] = [
    "rm",
    "rimraf",
    "unlink",
    "shred",
    "del",
    "erase",
    "del-cli",
    "remove-item",
    "ri",
];
/// These have an `rm` of their own, or run it on another computer. Or it's only a word for them.
const TOOLS: &str = " docker docker-compose podman kubectl helm gh aws gcloud az gsutil rclone svn hg jj dvc terraform vercel \
    wrangler fly flyctl firebase supabase heroku brew apt apt-get snap conda pip pip3 ssh adb which where type man help whatis \
    apropos hash alias unalias complete sed awk jq code ";
/// They run a text as a command, or one that stands between their words.
const RUNS: &str = " su script watch concurrently flock parallel entr start start-process saps invoke-command icm forfiles wsl ";

impl Walk<'_> {
    /// True: it stops there, as with `exit`.
    fn text(&mut self, command: &str, at: &mut State) -> bool {
        self.ok = None;
        let read = match self.deep < DEEP {
            true => parts(command, at.shell).ok(),
            false => None,
        };
        let Some((list, below)) = read else {
            if mentions(command) {
                self.vague(command, at);
            }
            return false;
        };
        self.deep += 1;
        let ended = self.list(&list, at, &below);
        self.deep -= 1;
        ended
    }

    /// What was asked for with `trap`, at the end.
    fn traps(&mut self, at: &mut State) {
        at.skips = false;
        for trap in std::mem::take(&mut at.traps) {
            self.again(&trap, at);
        }
    }

    /// A text that another shell filled in first, so a `~` is the home folder in it, also between quotes.
    fn again(&mut self, text: &str, at: &mut State) -> bool {
        let was = std::mem::replace(&mut self.again, true);
        let ended = self.text(&home_again(text), at);
        self.again = was;
        ended
    }

    /// True: it stops there.
    fn list(&mut self, all: &List, at: &mut State, below: &[String]) -> bool {
        let outer = at.maybe;
        let mut before = Join::Then;
        // How it was before the first part of this line that may not run.
        let mut sure: Option<State> = None;
        let mut skipped = false;
        self.ok = Some(true);
        // `cd a && rm b &` is on its own as a whole.
        let back = |n: usize| {
            let end = all[n..]
                .iter()
                .find(|(_, j)| matches!(j, Join::Then | Join::Back));
            end.is_some_and(|(_, j)| *j == Join::Back)
        };
        let mut aside: Option<State> = None;
        for (n, (node, join)) in all.iter().enumerate() {
            self.steps += 1;
            if self.steps > STEPS {
                self.out.unknown("a loop that is too long to follow", None);
                return true;
            }
            let last = std::mem::replace(&mut before, *join);
            let linked = matches!(last, Join::And | Join::Or);
            if !linked && last != Join::Pipe {
                if let Some(s) = sure.take() {
                    at.doubt(&s);
                }
                at.maybe = outer;
                if let Some(was) = aside.take() {
                    *at = was;
                }
                aside = back(n).then(|| at.clone());
            }
            // It depends on something that we know, such as whether a folder is there.
            skipped = match last {
                Join::And => self.ok == Some(false),
                Join::Or => self.ok == Some(true),
                Join::Pipe => skipped,
                _ => false,
            };
            if skipped {
                continue;
            }
            if linked && self.ok.is_none() && sure.is_none() {
                sure = Some(at.clone());
            }
            if linked && self.ok.is_none() {
                at.maybe |= last == Join::Or || self.asks;
            }
            let piped = last == Join::Pipe;
            if !piped {
                at.piped = None;
            }
            // In Bash both sides of a `|` are on their own, and so is what goes on in the background.
            let alone = !at.power() && (piped || *join == Join::Pipe);
            let was = alone.then(|| at.clone());
            let gives = (*join == Join::Pipe).then(|| self.passes(node, at, below));
            let watched =
                matches!(join, Join::And | Join::Or | Join::Pipe) || matches!(node, Node::Not(_));
            self.calm += usize::from(watched);
            let mut ended = self.node(node, at, below);
            self.calm -= usize::from(watched);
            if at.exits && self.calm == 0 && !watched && self.ok == Some(false) && !ended {
                (ended, self.end) = (true, End::Command);
            }
            if sure.is_some() && !(self.ok == Some(false) && last == Join::And) {
                self.ok = None;
            }
            if *join == Join::Back {
                // What comes after it doesn't wait for it.
                self.ok = Some(true);
            }
            if *join == Join::Back || aside.is_some() {
                ended = false;
            }
            if let Some(was) = was {
                *at = was;
                if ended && *join != Join::Pipe && at.exits && self.calm == 0 {
                    return true;
                }
            } else if ended && sure.is_none() {
                return true;
            } else if ended {
                self.maybe_ended(at);
            }
            at.piped = gives;
        }
        if let Some(s) = sure {
            at.doubt(&s);
        }
        if let Some(was) = aside {
            *at = was;
        }
        at.maybe = outer;
        false
    }

    fn node(&mut self, node: &Node, at: &mut State, below: &[String]) -> bool {
        match node {
            Node::One(w) => return self.one(w, at, below),
            Node::Not(node) => {
                let ended = self.node(node, at, below);
                self.ok = self.ok.map(|ok| !ok);
                return ended;
            }
            Node::Set(name, value) => {
                if at.power() {
                    let mut names = vec![];
                    power::set_in(value, &mut names);
                    names.iter().for_each(|n| forget(n, at));
                    self.members(value);
                }
                let got = self.values(value, at);
                // `$x = Remove-Item a`
                let runs = match value.first().and_then(|w| w.first()) {
                    Some(Part::Text(t, false)) => {
                        t.starts_with(|c: char| c.is_alphabetic() || c == '[')
                    }
                    _ => false,
                };
                if runs {
                    self.one(&Words::of(value.clone()), at, below);
                } else {
                    self.within(value, at);
                }
                at.vars.insert(name.clone(), got);
                self.ok = Some(true);
            }
            Node::Own(list) => {
                let mut own = at.clone();
                own.traps = vec![];
                let was = std::mem::take(&mut self.forked);
                self.list(list, &mut own, below);
                let ok = self.ok.filter(|_| !self.forked);
                self.forked = was;
                self.traps(&mut own);
                self.ok = ok;
            }
            Node::Same(list) => return self.list(list, at, below),
            Node::If(looks, ways, other) => return self.ways(looks, ways, *other, at, below),
            Node::For(name, of, does) => {
                let of = match of {
                    Some(words) => {
                        self.within(words, at);
                        self.values(words, at)
                    }
                    // `for f; do`
                    None if !name.is_empty() => at.vars.get("@").cloned().flatten(),
                    None => None,
                };
                let skips = at.skips;
                match of.filter(|all| all.len() <= MANY) {
                    Some(all) => {
                        for v in all {
                            at.vars.insert(name.clone(), Some(vec![v]));
                            if self.list(does, at, below) {
                                match self.end {
                                    End::Command | End::Thrown | End::Call => return true,
                                    End::Loop => break,
                                    End::Turn => {}
                                }
                            }
                        }
                    }
                    None => {
                        self.forget(does, at);
                        at.vars.insert(name.clone(), None);
                        self.perhaps(does, at, below);
                    }
                }
                at.skips = skips;
                self.ok = Some(true);
            }
            Node::While(looks, does) => {
                let piped = at.piped.take().and_then(Piped::sure);
                let skips = at.skips;
                self.forget(looks, at);
                self.forget(does, at);
                let was = at.clone();
                self.calm += 1;
                self.list(looks, at, below);
                self.calm -= 1;
                let gets = reads(looks);
                let same = |all: &Vec<Val>| {
                    let raw = gets.as_ref().is_some_and(|g| g.1);
                    cfg!(windows) || !all.iter().any(|v| self.changes(v, raw, at))
                };
                let piped = piped.filter(same);
                // `find … | while read -r f; do`
                match (gets, piped) {
                    (Some((name, _)), Some(found)) => {
                        for v in lines(found) {
                            at.vars.insert(name.clone(), Some(vec![v]));
                            if self.list(does, at, below) && self.end != End::Turn {
                                break;
                            }
                        }
                    }
                    _ => self.perhaps(does, at, below),
                }
                at.doubt(&was);
                at.skips = skips;
                self.ok = Some(true);
            }
            Node::Scope(list) => {
                let vars = at.vars.clone();
                let ended = self.list(list, at, below);
                own_names(vars, list, at);
                return ended && self.end != End::Call;
            }
            Node::Try(does, catches, last) => {
                let mut ended = self.list(does, at, below);
                let thrown = ended && self.end == End::Thrown;
                let end = self.end;
                for c in catches {
                    self.perhaps(c, at, below);
                }
                ended &= !(thrown && !catches.is_empty());
                if self.list(last, at, below) {
                    return true;
                }
                self.end = end;
                self.ok = None;
                return ended;
            }
            Node::Def(name, list) => {
                at.defs.insert(name.clone(), list.clone());
                self.ok = Some(true);
            }
        }
        false
    }

    /// Whether `read` makes another name of this. `raw`: with `-r`.
    fn changes(&self, v: &Val, raw: bool, at: &State) -> bool {
        let odd = |n: &str| !raw && n.contains('\\') || n.contains('\n') || n.trim() != n;
        match v {
            Val::Is(t) | Val::Text(t) => t.lines().any(odd),
            Val::Glob(_) | Val::Found(_) => {
                let names = self.now(&Arg::from(v.clone()), at);
                // What is in front of a name isn't always in what `read` gets.
                names.iter().any(|n| n.split('/').any(odd))
            }
            Val::Out(all) => all.iter().any(|v| self.changes(v, raw, at)),
            _ => false,
        }
    }

    /// Something that may or may not run.
    fn perhaps(&mut self, list: &List, at: &mut State, below: &[String]) {
        let was = at.clone();
        at.maybe = true;
        if self.list(list, at, below) {
            self.maybe_ended(at);
        }
        at.maybe = was.maybe;
        at.doubt(&was);
    }

    /// What comes now only runs when that didn't stop it.
    fn maybe_ended(&mut self, at: &mut State) {
        self.forked = true;
        match self.end {
            // That's for when something is wrong.
            End::Loop | End::Turn => at.skips = true,
            _ => {}
        }
    }

    fn ways(
        &mut self,
        looks: &List,
        ways: &[List],
        other: bool,
        at: &mut State,
        below: &[String],
    ) -> bool {
        let piped = at.piped.clone();
        if !looks.is_empty() {
            self.calm += 1;
            self.list(looks, at, below);
            self.calm -= 1;
        }
        let is = self.ok.filter(|_| !looks.is_empty());
        at.piped = piped;
        let ways = match is {
            Some(true) => &ways[..1],
            Some(false) => &ways[1..],
            None => ways,
        };
        if is == Some(true) || is == Some(false) && other && ways.len() == 1 {
            return self.list(&ways[0], at, below);
        }
        self.ok = Some(true);
        if ways.is_empty() {
            return false;
        }
        let was = at.clone();
        let (mut ends, mut skips): (Vec<State>, _) = (vec![], false);
        for way in ways {
            let mut own = was.clone();
            own.maybe = true;
            match self.list(way, &mut own, below) {
                true => {
                    self.forked = true;
                    skips |= matches!(self.end, End::Loop | End::Turn);
                }
                false => ends.push(own),
            }
        }
        if !other {
            ends.push(was.clone());
        }
        let Some(first) = ends.pop() else { return true };
        *at = ends.iter().fold(first, |mut all, e| {
            all.doubt(e);
            let new = e.traps.iter().filter(|t| !was.traps.contains(t)).cloned();
            all.traps.extend(new.collect::<Vec<_>>());
            all
        });
        at.maybe = was.maybe;
        at.skips |= skips;
        self.ok = None;
        false
    }

    /// What a loop changes isn't known at the beginning of its second turn.
    fn forget(&self, list: &List, at: &mut State) {
        let mut names = vec![];
        changed(list, &mut names);
        for n in names {
            forget(&n, at);
        }
    }

    /// Commands in a word: `echo "$(rm a)"`. True: one of them went to another folder.
    fn inside(&mut self, words: &[Vec<Part>], at: &State) -> bool {
        let mut went = false;
        for part in words.iter().flatten() {
            went |= match part {
                Part::Or(.., other) => self.inside(std::slice::from_ref(other), at),
                Part::List(all) => self.inside(all, at),
                _ => false,
            };
            let (Part::Run(t) | Part::Told(t) | Part::Block(t) | Part::Hash(t)) = part else {
                continue;
            };
            if !Self::matters(t, at) {
                continue;
            }
            let mut own = at.clone();
            own.traps = vec![];
            if matches!(part, Part::Block(_)) {
                // `ForEach-Object { … }`: the thing itself.
                own.vars.insert("_".into(), at.found());
            }
            own.piped = None;
            self.text(t, &mut own);
            went |= own.cwd != at.cwd;
        }
        went
    }

    // ---------- one command

    /// True: it stops there.
    fn one(&mut self, w: &Words, at: &mut State, below: &[String]) -> bool {
        if at.power() {
            return self.power_one(w, at);
        }
        self.inside(&w.all, at);
        self.ok = None;
        // `A=1 B=2`, or before a command that only gets to see them.
        let sets = w.all.iter().take_while(|w| assigned(w).is_some()).count();
        if sets == w.all.len() {
            w.all.iter().for_each(|w| self.assign(w, at));
            // `x=$(npm test)` ends as what is in there.
            let runs = |p: &Part| !matches!(p, Part::Text(..) | Part::Var(..) | Part::List(_));
            self.ok = (!w.all.iter().flatten().any(runs)).then_some(true);
            self.asks = false;
            return false;
        }
        let words = &w.all[sets..];
        let mut all: Vec<Arg> = vec![];
        for (n, word) in words.iter().enumerate() {
            let got = self.arg(word, at);
            match got.as_slice() {
                // `$RM old`
                [one] if n == 0 && one.known() && !one.quoted && one.text.contains(' ') => {
                    all.extend(one.text.split_whitespace().map(Arg::is));
                }
                _ => all.extend(got),
            }
        }
        let was = at.piped.clone();
        if let Some(given) = self.given(w, below, at) {
            at.piped = Some(given);
        }
        let ended = self.run(&all, words, at);
        at.piped = was;
        ended
    }

    /// What a command reads, when that is in the command itself or in a file.
    fn given(&mut self, w: &Words, below: &[String], at: &State) -> Option<Piped> {
        if let Some(word) = &w.given {
            let all = self.arg(word, at);
            let text = match all.as_slice() {
                [a] if a.found.is_some() => a.found.clone().map(|f| vec![Val::Found(f)]),
                // One of the names that a pattern stands for, or all of them.
                [a] if a.known() && a.glob && !a.star => Some(vec![Val::Glob(a.text.clone())]),
                [a] if a.known() && !a.glob => Some(vec![Val::Text(format!("{}\n", a.text))]),
                _ => None,
            };
            return Some(Piped {
                says: all.iter().any(|a| mentions(&a.text)),
                vals: text,
                ..Piped::default()
            });
        }
        if let Some(text) = w.below.and_then(|n| below.get(n)) {
            return Some(Piped {
                vals: Some(vec![Val::Text(text.clone())]),
                says: mentions(text),
                raw: true,
                ..Piped::default()
            });
        }
        w.reads.then(Piped::default)
    }

    /// What goes through the `|` behind this command.
    fn passes(&mut self, node: &Node, at: &State, below: &[String]) -> Piped {
        let before = at.piped.clone().unwrap_or_default();
        let mut text = String::new();
        spoken(node, below, &mut text);
        let mut own = at.clone();
        if let Node::One(w) = node
            && let Some(given) = self.given(w, below, at)
        {
            own.piped = Some(given);
        }
        Piped {
            vals: self.gives(node, &own),
            says: before.says || mentions(&text),
            near: self.near(node, at, before.near),
            // As far as it's still the same text.
            raw: own.piped.is_some_and(|p| p.raw),
        }
    }

    /// Programs that only give names from the folder where they run.
    fn near(&mut self, node: &Node, at: &State, before: Option<String>) -> Option<String> {
        let Node::One(w) = node else { return None };
        let all: Vec<Arg> = w.all.iter().flat_map(|w| self.arg(w, at)).collect();
        let (first, args) = all.split_first()?;
        let inner = |a: &Arg| {
            a.known() && !a.text.contains("..") && !whole(&a.text) && !a.text.starts_with('/')
        };
        if !args.iter().all(inner) {
            return None;
        }
        // Without it these give the text of files.
        let only = |a: &Arg| {
            a.text.starts_with("--files")
                || a.option() && !a.text.starts_with("--") && a.text.contains(['l', 'L'])
        };
        match program(&first.text).as_str() {
            "grep" | "rg" if at.piped.is_none() && !args.iter().any(only) => None,
            "ls" | "find" | "fd" | "rg" => at.cwd.clone().map(here),
            "git" if args.first().is_some_and(|a| a.text == "ls-files") => at.cwd.clone().map(here),
            "grep" if at.piped.is_none() => at.cwd.clone().map(here),
            "grep" | "sort" | "uniq" | "head" | "tail" | "tac" | "tr" | "cut" => before,
            _ => None,
        }
    }

    /// Something that deletes, in a part that can't be followed.
    fn vague(&mut self, text: &str, at: &State) {
        let under = at.cwd.clone().filter(|_| !leaves(text)).map(here);
        self.out.unknown(text, under);
    }

    /// `NAME=value`
    fn assign(&mut self, word: &[Part], at: &mut State) {
        let Some((name, value)) = assigned(word) else {
            return;
        };
        let (short, more) = match name.strip_suffix('+') {
            Some(n) => (n, true),
            None => (name, false),
        };
        let list = format!("{short}[@]");
        if let [_, Part::List(all)] = word {
            let odd = |w: &Vec<Part>| matches!(w.first(), Some(Part::Text(t, false)) if t.starts_with('['));
            let mut got = match all.iter().any(odd) {
                true => None,
                false => self.values(all, at),
            };
            if more {
                let before = at.vars.get(&list).cloned().flatten();
                got = before.zip(got).map(|(a, b)| [a, b].concat());
            }
            // `$name` is the first one.
            let first = match got.as_deref() {
                Some([v @ Val::Is(_), ..]) => Some(vec![v.clone()]),
                _ => None,
            };
            at.vars.insert(short.into(), first);
            at.vars.insert(list, got);
            return;
        }
        // `name[0]=value`
        if at.vars.contains_key(&list) || short.contains('[') {
            return forget(short, at);
        }
        // A star stays a star here, and `~` is the only sign that's filled in.
        let home = usize::from(value.starts_with('~'));
        let mut all = vec![
            Part::Text(value[..home].into(), false),
            Part::Text(value[home..].into(), true),
        ];
        // Bash doesn't cut it at its spaces here, and leaves a star as it is.
        all.extend(word[1..].iter().cloned().map(|p| match p {
            Part::Var(n, _) => Part::Var(n, true),
            Part::Run(t) => Part::Told(t),
            Part::Text(t, _) => Part::Text(t, true),
            Part::Or(n, _, other) => Part::Or(n, true, other),
            p => p,
        }));
        let got = match more {
            true => None,
            false => self.values(&[all], at),
        };
        at.vars.insert(short.into(), got);
    }

    fn run(&mut self, all: &[Arg], words: &[Vec<Part>], at: &mut State) -> bool {
        let Ok(inner) = said::unwrapped(all) else {
            let text = together(all);
            if mentions(&text) {
                self.vague(&text, at);
            }
            return false;
        };
        let Some((first, args)) = inner.split_first() else {
            // `command -v node`
            self.asks = true;
            return false;
        };
        self.ok = None;
        let names = args.iter().filter(|a| a.known() && a.text.len() < 1000);
        let names: Vec<String> = names
            .map(|a| a.text.replace('\\', "/").to_lowercase())
            .collect();
        let name = match first.hole {
            Some(_) => "?".into(),
            None => program(&first.text),
        };
        let power = at.power();
        let is = format!(" {name} ");
        if SURE.contains(&is) {
            self.ok = Some(true);
        }
        self.asks = ASKS.contains(&is);
        if power {
            self.power_forgets(&name, args, at);
        }
        // A function goes before a program with the same name.
        let own = at
            .defs
            .get(&name)
            .filter(|_| inner.len() == all.len())
            .cloned();
        if let Some(list) = own {
            let ended = match power {
                true => self.power_call(&list, at),
                false => self.call(&list, args, at),
            };
            self.words.extend(names);
            return ended;
        }
        match name.as_str() {
            "throw" if power => {
                self.end = End::Thrown;
                return true;
            }
            "exit" | "return" | "break" | "continue" => {
                self.ok = match args.first() {
                    Some(a) if a.known() && !power => Some(a.text == "0"),
                    _ => None,
                };
                self.end = match name.as_str() {
                    "break" => End::Loop,
                    "continue" => End::Turn,
                    "return" if power => End::Call,
                    _ => End::Command,
                };
                return true;
            }
            "false" => self.ok = Some(false),
            "popd" | "pop-location" => self.goes(&name, args, at),
            "cd" | "chdir" | "pushd" | "set-location" | "sl" | "push-location" if power => {
                let args = self.power_place(args);
                self.goes(&name, &args, at);
            }
            "cd" | "chdir" | "pushd" | "set-location" | "sl" | "push-location" => {
                self.goes(&name, args, at);
            }
            "test-path" if power => self.ok = self.power_truth(args, at),
            "rename-item" | "rni" | "ren" if power => self.power_moves(args, true, at),
            "move-item" | "move" | "mi" | "mv" if power => self.power_moves(args, false, at),
            "new-item" | "ni" if power => self.power_makes(args, at),
            "ln" if !power && args.iter().any(|a| a.option() && a.text.contains('s')) => {
                let names: Vec<&Arg> = args.iter().filter(|a| !a.option()).collect();
                let short = |a: &Arg| {
                    let name = a.text.trim_end_matches('/').rsplit('/').next();
                    Arg::is(name.unwrap_or_default())
                };
                let to = match names.as_slice() {
                    [one] => Some(short(one)),
                    [.., to] => Some((*to).clone()),
                    [] => None,
                };
                self.links(to.as_ref(), at);
            }
            // It isn't followed what its new name does.
            "set-alias" | "sal" | "new-alias" | "nal" if power && mentions(&together(args)) => {
                let text = format!("{name} {}", together(args));
                self.out.unknown(&text, None);
            }
            "[" | "[[" | "test" | "test-path" => self.ok = self.truth(args, at),
            "ls" | "dir" | "stat" | "get-item" | "gi" => {
                let mut names = args.iter().filter(|a| !a.option());
                let there = |a: &Arg| self.there(a, at).is_some_and(|t| t.is_some());
                self.ok = names.all(there).then_some(true);
            }
            "rm" | "unlink" | "shred" if !power => {
                let gone = |a: &Arg| !a.option() && self.there(a, at) == Some(None);
                // It says no to a name that isn't there.
                let force = |a: &Arg| {
                    a.text == "--force"
                        || a.option() && !a.text.starts_with("--") && a.text.contains('f')
                };
                self.ok = (!args.iter().any(force) && args.iter().any(gone)).then_some(false);
                self.unix(args, at)
            }
            "rmdir" if !power => {}
            "mkdir" if !power => self.ok = self.makes(args, at),
            "shopt" if !power => {
                let on = match args.first().map(|a| a.text.as_str()) {
                    Some("-s") => true,
                    Some("-u") => false,
                    _ => return false,
                };
                args[1..].iter().for_each(|a| glob_option(&a.text, on, at));
            }
            "set" if !power => self.sets(args, at),
            "shift" if !power => {
                let n = args
                    .first()
                    .map_or(Some(1), |a| a.text.parse::<usize>().ok());
                let all = at.vars.get("@").cloned().flatten();
                match (n, all) {
                    (Some(n), Some(all)) if single(&all) => {
                        let left = all.get(n..).unwrap_or(&[]).to_vec();
                        self.positions(left, at);
                    }
                    _ => self.no_positions(at),
                }
            }
            "source" | "." if !power => {
                self.ok = None;
                let runs = |p: &Part| matches!(p, Part::Run(t) if mentions(t));
                let says = at.piped.as_ref().is_some_and(|p| p.says);
                if says || words.iter().flatten().any(runs) {
                    self.vague(&format!("{name} {}", together(args)), at);
                }
                let names = self.files(args, at);
                self.used.extend(names);
            }
            "remove-item" | "rm" | "ri" | "del" | "erase" | "rd" | "rmdir" if power => {
                self.power_deletes(args, at)
            }
            "rimraf" | "del-cli" => {
                for a in args.iter().filter(|a| !a.option()) {
                    // It fills in a star itself.
                    match a.text.contains("**") {
                        true => self.out.unknown(&a.text, None),
                        false => self.add(
                            &Arg {
                                star: false,
                                ..a.clone()
                            },
                            true,
                            at,
                        ),
                    }
                }
            }
            "git" => self.git(args, at),
            "find" if !power => self.find(args, at),
            "xargs" => self.xargs(args, at),
            "cmd" => {
                // Git Bash makes `/s` of `//s`.
                let args: Vec<Arg> = args.iter().map(|a| slashed(a, power)).collect();
                // Options can stand together: `/q/c`. And `/r` is the old name of `/c`.
                let on = |a: &Arg| {
                    let t = a.text.to_ascii_lowercase();
                    let ends = ["/c", "/k", "/r"].iter().filter_map(|o| t.find(o));
                    ends.min().filter(|_| t.starts_with('/'))
                };
                let found = args.iter().enumerate();
                match found.filter_map(|(n, a)| Some((n, on(a)?))).next() {
                    Some((n, o)) => {
                        let mut all = args[n..].to_vec();
                        all[0].text = all[0].text[o + 2..].trim_start().to_string();
                        if all[0].text.is_empty() {
                            all.remove(0);
                        }
                        self.cmd(&all, at);
                    }
                    // `echo del a | cmd`
                    None if at.piped.as_ref().is_some_and(|p| p.says) => {
                        self.vague("what comes through the | into cmd", at);
                    }
                    None => {}
                }
            }
            "powershell" | "pwsh" => self.power_shell(args, at),
            "bash" | "sh" | "zsh" | "dash" | "ksh" => self.bash(args, words, at),
            "robocopy" => {
                let args: Vec<Arg> = args.iter().map(|a| slashed(a, power)).collect();
                let (how, places): (Vec<&Arg>, Vec<&Arg>) = args
                    .iter()
                    .partition(|a| a.text.starts_with('/') && !a.text[1..].contains('/'));
                let takes = |a: &&Arg| ["/mir", "/purge"].contains(&a.text.to_lowercase().as_str());
                if how.iter().any(takes) {
                    self.empties("robocopy", places.get(1).copied(), at);
                }
                let moves = |a: &&Arg| ["/mov", "/move"].contains(&a.text.to_lowercase().as_str());
                if let (true, Some(from)) = (how.iter().any(moves), places.first()) {
                    self.went(vec![(*from).clone()], places.get(1).copied(), at);
                }
            }
            "rsync" if args.iter().any(|a| a.text == "--remove-source-files") => {
                self.takes(args, 0, 1, at);
                if args.iter().any(|a| a.text.starts_with("--del")) {
                    let to = args.iter().rfind(|a| !a.option());
                    self.empties("rsync", to, at);
                }
            }
            "rsync" if args.iter().any(|a| a.text.starts_with("--del")) => {
                let to = args.iter().rfind(|a| !a.option());
                // On another computer.
                if !to.is_some_and(|a| a.text.find(':').is_some_and(|n| n > 1)) {
                    self.empties("rsync", to, at);
                }
            }
            // `Get-Item a | % Delete`
            "foreach-object" | "%"
                if power && args.iter().any(|a| a.text.eq_ignore_ascii_case("delete")) =>
            {
                self.out.unknown("a file that is deleted with Delete", None);
            }
            "invoke-expression" | "iex" if args.is_empty() => {
                let piped = at.piped.take().unwrap_or_default();
                match piped.vals.as_deref() {
                    Some([Val::Is(t)]) => return self.again(t, at),
                    _ if piped.says => {
                        self.vague("what comes through the | into Invoke-Expression", at);
                    }
                    _ => {}
                }
            }
            "eval" | "invoke-expression" | "iex" => {
                let text: Vec<&str> = args.iter().map(|a| a.text.as_str()).collect();
                let text = text.join(" ");
                match args.iter().all(Arg::known) {
                    true => return self.again(&text, at),
                    false if mentions(&text) || self.doubtful(args, at) => self.vague(&text, at),
                    false => {}
                }
            }
            "trap" => {
                // Between single quotes it's filled in at the end.
                let text = words.get(1).and_then(|w| plain(w));
                match (text, args.first()) {
                    (Some(t), _) if t == "-" || t.is_empty() => at.traps.clear(),
                    (Some(t), _) => at.traps.push(t),
                    (None, Some(a)) if a.known() => at.traps.push(a.text.clone()),
                    (None, Some(a)) if mentions(&a.text) => self.vague(&a.text, at),
                    _ => {}
                }
            }
            "export" | "local" | "declare" | "readonly" | "typeset" => {
                words.iter().for_each(|w| self.assign(w, at));
            }
            "read" | "mapfile" | "readarray" | "unset" => {
                for a in args {
                    forget(&a.text, at);
                }
            }
            "mv" if !power => self.moves(args, at),
            "tar" | "bsdtar" if args.iter().any(|a| a.text == "--remove-files") => {
                self.tar(args, at);
            }
            // These take the original away too.
            "zip" if args.iter().any(|a| a.option() && zips(&a.text)) => {
                self.takes(args, 1, 0, at);
            }
            "7z" | "7za" | "7zz" if args.iter().any(|a| a.text == "-sdel") => {
                self.takes(args, 2, 0, at);
            }
            "move" => {
                let names = self.files(args, at);
                if let Some((to, from)) = names.split_last() {
                    self.moved
                        .extend(from.iter().map(|f| (to.clone(), Was::Path(f.clone()))));
                    self.used.extend_from_slice(from);
                }
            }
            _ => {
                if self.may_delete(&is, first, args, at) {
                    self.vague(&format!("{} {}", first.text, together(args)), at);
                } else if !LOOKS.contains(&is) {
                    // `npm run build` isn't about a file with that name.
                    let script = SCRIPTS.contains(&is);
                    let names = args
                        .iter()
                        .filter(|a| !script || a.text.contains(['/', '\\', '.']));
                    let names: Vec<Arg> = names.cloned().collect();
                    let names = self.files(&names, at);
                    self.used.extend(names);
                }
            }
        }
        // After it: these can be what it makes.
        self.words.extend(names);
        false
    }

    /// Whether a program that isn't known here can be about to delete something.
    fn may_delete(&self, is: &str, first: &Arg, args: &[Arg], at: &State) -> bool {
        if first.hole.is_some() {
            // `$(which rm) a`
            if mentions(&first.text) {
                return true;
            }
            return self.doubtful(std::slice::from_ref(first), at);
        }
        if RUNS.contains(is) {
            return args.iter().any(|a| mentions(&a.text));
        }
        if LOOKS.contains(is) || TOOLS.contains(is) || SCRIPTS.contains(is) {
            return false;
        }
        // `fd -e log -x rm`, `strace rm a`. Not `ollama rm mistral`.
        let Some(n) = args
            .iter()
            .position(|a| !a.quoted && DELETES.contains(&program(&a.text).as_str()))
        else {
            return false;
        };
        let runs = n > 0 && args[n - 1].text.starts_with('-');
        let there =
            |a: &Arg| !a.known() || a.glob || self.there(a, at).is_some_and(|t| t.is_some());
        runs || args[n + 1..].iter().filter(|a| !a.option()).any(there)
    }

    /// Something with a value that the command itself gives, and it isn't sure which. And there is a delete in the command.
    fn doubtful(&self, args: &[Arg], at: &State) -> bool {
        let set = |a: &Arg| {
            let mut names = a.text.split('$').skip(1);
            a.hole.is_some()
                && names.any(|n| {
                    let name: String = n
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    at.vars.contains_key(&name)
                })
        };
        self.source && args.iter().any(set)
    }

    /// A program that deletes in `to` what isn't in the place it copies from.
    fn empties(&mut self, name: &str, to: Option<&Arg>, at: &State) {
        let under = to
            .filter(|a| a.known())
            .and_then(|a| self.path(&a.text, at));
        let under = under.map(here);
        let text = format!("what {name} deletes in {}", to.map_or("", |a| &a.text));
        self.out.unknown(&text, under);
    }

    /// `mv a b`, `mv -t b a`: what is in `b` later can be what was `a`.
    fn moves(&mut self, args: &[Arg], at: &State) {
        let (mut to, mut from, mut n, mut names) = (None, vec![], 0, false);
        while let Some(a) = args.get(n) {
            n += 1;
            if names || !a.option() {
                from.push(a.clone());
            } else if a.text == "--" {
                names = true;
            } else if a.text == "-t" || a.text == "--target-directory" {
                to = Some(args.get(n).cloned().unwrap_or_default());
                n += 1;
            } else if let Some(t) = a.text.strip_prefix("--target-directory=") {
                to = Some(Arg::is(t));
            } else if let Some(t) = a.text.strip_prefix("-t") {
                to = Some(Arg::is(t));
            } else if a.text == "-S" {
                n += 1;
            }
        }
        let to = to.or_else(|| from.pop()).unwrap_or_default();
        // When nobody knows where it goes, it can be in all that is deleted later.
        let known = Some(&to).filter(|t| t.known() && !t.glob && !t.text.is_empty());
        let to = known.and_then(|t| self.path(&t.text, at));
        let to = to.map(|p| low(&p)).unwrap_or_default();
        for a in from {
            let path = Some(&a)
                .filter(|a| a.known())
                .and_then(|a| self.path(&a.text, at));
            let one = match (a.found, path) {
                (Some(f), _) => Was::Found(f),
                (None, Some(p)) => Was::Path(low(&p)),
                _ if a.new && a.hole.is_none() => continue,
                _ => {
                    let under = at.cwd.clone().filter(|_| a.inside).map(here);
                    Was::Unknown(format!("{}, moved before", a.text), under)
                }
            };
            self.used.push(match &one {
                Was::Path(p) => p.clone(),
                Was::Found(f) => low(&f.root),
                // It can be any of them.
                Was::Unknown(..) => String::new(),
            });
            self.moved.push((to.clone(), one));
        }
    }

    /// `tar czf a.tgz --remove-files old`
    fn tar(&mut self, args: &[Arg], at: &State) {
        let mut own = at.clone();
        // It reads them first, so they can't be moved away before it.
        own.maybe = true;
        let mut n = 0;
        while let Some(a) = args.get(n) {
            n += 1;
            let first = n == 1 && !a.text.starts_with('-');
            if a.text.starts_with("--") {
                let takes = ["--file", "--exclude", "--directory", "--transform"];
                n += usize::from(takes.contains(&a.text.as_str()));
                if a.text.starts_with("--directory") {
                    own.cwd = None;
                }
                if a.text.starts_with("--files-from") {
                    self.out.unknown(&format!("tar {}", together(args)), None);
                }
                continue;
            }
            if !first && !a.option() {
                self.add(a, true, &own);
                continue;
            }
            for c in a.text.trim_start_matches('-').chars() {
                match c {
                    'C' => {
                        let to = args.get(n).filter(|a| a.known() && !a.glob);
                        own.cwd = to.and_then(|a| self.path(&a.text, &own));
                    }
                    'T' => self.out.unknown(&format!("tar {}", together(args)), None),
                    'f' | 'X' | 'b' | 'g' | 'H' | 'I' | 'K' | 'L' | 'N' | 'V' | 'F' => {}
                    _ => continue,
                }
                n += 1;
            }
        }
    }

    /// A program that puts files somewhere else and then deletes them. Its first and last names aren't about those.
    fn takes(&mut self, args: &[Arg], first: usize, last: usize, at: &State) {
        let mut own = at.clone();
        own.maybe = true;
        let all: Vec<&Arg> = args.iter().filter(|a| !a.option()).collect();
        let to = all.len().saturating_sub(last);
        for a in all.get(first..to).unwrap_or(&[]) {
            self.add(a, true, &own);
        }
    }

    /// `mkdir a`: it fails when that is there already. None: not known.
    fn makes(&self, args: &[Arg], at: &State) -> Option<bool> {
        let all = args.iter().any(|a| {
            a.option()
                && (a.text == "--parents" || !a.text.starts_with("--") && a.text.contains('p'))
        });
        let mut ok = Some(true);
        for a in args.iter().filter(|a| !a.option()) {
            match (self.there(a, at)?, all) {
                (None, true) | (Some(true), true) => {}
                (None, false) => {
                    // The folder that it comes in has to be there.
                    let text = a.text.trim_end_matches('/');
                    if let Some((up, _)) = text.rsplit_once('/') {
                        ok = ok.filter(|_| self.there(&Arg::is(up), at).flatten() == Some(true));
                    }
                }
                (Some(_), _) => return Some(false),
            }
        }
        ok
    }

    /// `set -e`, `set -f`, `set -- a b`
    fn sets(&mut self, args: &[Arg], at: &mut State) {
        let mut n = 0;
        while let Some(a) = args.get(n) {
            let on = a.text.starts_with('-');
            if !on && !a.text.starts_with('+') || a.text == "--" || a.text == "-" {
                break;
            }
            n += 1;
            let mut exits = a.text.contains('e');
            let mut off = a.text.contains('f');
            if a.text.ends_with('o') {
                let name = args.get(n).map_or("", |a| a.text.as_str());
                exits |= name == "errexit";
                off |= name == "noglob";
                n += 1;
            }
            if exits {
                at.exits = on;
            }
            if off {
                at.globs.off = on;
            }
        }
        if n < args.len() {
            let rest = &args[n + usize::from(args[n].text == "--")..];
            match vals(rest) {
                Some(all) => self.positions(all, at),
                None => self.no_positions(at),
            }
        }
    }

    /// `$1`, `$2` and `$@`.
    fn positions(&mut self, all: Vec<Val>, at: &mut State) {
        self.no_positions(at);
        // One pattern can become more than one name, and then nobody knows which is which after it.
        let sure = match self.single {
            true => all.len(),
            false => all
                .iter()
                .take_while(|v| matches!(v, Val::Is(_) | Val::New | Val::Out(_)))
                .count(),
        };
        for (n, v) in all.iter().take(sure).enumerate() {
            at.vars.insert((n + 1).to_string(), Some(vec![v.clone()]));
        }
        for name in ["@", "*"] {
            at.vars.insert(name.into(), Some(all.clone()));
        }
    }

    fn no_positions(&mut self, at: &mut State) {
        for name in ["@", "*", "1", "2", "3", "4", "5", "6", "7", "8", "9"] {
            at.vars.insert(name.into(), None);
        }
    }

    /// A function of the command itself. True: it stops there.
    fn call(&mut self, list: &List, args: &[Arg], at: &mut State) -> bool {
        if self.deep >= DEEP {
            if self.source {
                self.vague("a function that calls itself", at);
            }
            return false;
        }
        self.deep += 1;
        let was = at.vars.clone();
        match vals(args) {
            Some(all) => self.positions(all, at),
            None => {
                self.no_positions(at);
                let sure = args.iter().take_while(|a| a.known() && !a.glob);
                for (n, a) in sure.enumerate() {
                    let v = Val::Is(a.text.clone());
                    at.vars.insert((n + 1).to_string(), Some(vec![v]));
                }
            }
        }
        let forked = std::mem::take(&mut self.forked);
        self.list(list, at, &[]);
        self.ok = self.ok.filter(|_| !self.forked);
        self.forked = forked;
        for name in ["@", "*", "1", "2", "3", "4", "5", "6", "7", "8", "9"] {
            match was.get(name) {
                Some(v) => at.vars.insert(name.into(), v.clone()),
                None => at.vars.remove(name),
            };
        }
        self.deep -= 1;
        false
    }

    /// A function in PowerShell. What it gets isn't followed, and what it sets only counts in there.
    fn power_call(&mut self, list: &List, at: &mut State) -> bool {
        if self.deep >= DEEP {
            if self.source {
                self.vague("a function that calls itself", at);
            }
            return false;
        }
        self.deep += 1;
        let vars = at.vars.clone();
        at.vars.insert("args".into(), None);
        if at.piped.take().is_some() {
            at.vars.insert("_".into(), None);
        }
        let ended = self.list(list, at, &[]);
        own_names(vars, list, at);
        self.ok = None;
        self.deep -= 1;
        ended && self.end != End::Call
    }

    /// Another Bash, with its command in one of the words or in what it reads.
    fn bash(&mut self, args: &[Arg], words: &[Vec<Part>], at: &State) {
        let mut own = at.clone();
        own.shell = Shell::Bash;
        own.piped = None;
        own.traps = vec![];
        own.exits = false;
        own.globs = Globs::default();
        // It gets only what was exported, and that isn't followed.
        own.vars = HashMap::new();
        for name in at.vars.keys().filter_map(|n| n.strip_prefix("env:")) {
            own.vars.insert(name.to_uppercase(), None);
        }
        let (mut n, mut text, mut reads) = (0, false, false);
        while let Some(a) = args.get(n) {
            let t = a.text.as_str();
            if !(a.option() || t.starts_with('+')) || t.len() < 2 {
                break;
            }
            n += 1;
            if t == "--" {
                break;
            }
            if t.starts_with("--") {
                n += usize::from(t == "--rcfile" || t == "--init-file");
                continue;
            }
            text |= t.contains('c');
            reads |= t.contains('s');
            own.exits |= t.starts_with('-') && t.contains('e');
            for c in t.chars().filter(|c| "oO".contains(*c)) {
                let name = args.get(n).map_or("", |a| a.text.as_str());
                match c {
                    'O' => glob_option(name, t.starts_with('-'), &mut own),
                    _ => own.exits |= name == "errexit",
                }
                n += 1;
            }
        }
        let rest = args.get(n..).unwrap_or(&[]);
        if text {
            let Some((command, names)) = rest.split_first() else {
                return;
            };
            if !command.known() {
                if mentions(&command.text) || self.doubtful(rest, at) {
                    self.vague(&command.text, at);
                }
                return;
            }
            match vals(names.get(1..).unwrap_or(&[])) {
                Some(all) => self.positions(all, &mut own),
                None => self.no_positions(&mut own),
            }
            return self.inner(&command.text, &mut own);
        }
        if rest.is_empty() || reads || rest[0].text == "-" || rest[0].text == "/dev/stdin" {
            let piped = at.piped.clone().unwrap_or_default();
            match piped.text() {
                Some(t) => self.inner(t, &mut own),
                None if piped.says => self.vague("what comes through the | into bash", at),
                None => {}
            }
            return;
        }
        // `bash <(echo rm a)`
        if words
            .iter()
            .flatten()
            .any(|p| matches!(p, Part::Run(t) if mentions(t)))
        {
            self.vague(&format!("bash {}", together(args)), at);
        }
        let names = self.files(args, at);
        self.used.extend(names);
    }

    fn power_shell(&mut self, args: &[Arg], at: &State) {
        let mut own = State {
            shell: Shell::PowerShell,
            piped: None,
            traps: vec![],
            vars: at.vars.clone(),
            began: at.cwd.clone(),
            ..at.clone()
        };
        own.vars.retain(|n, _| n.starts_with("env:"));
        let mut n = 0;
        while let Some(a) = args.get(n) {
            let t = a.text.to_lowercase();
            let is = |full: &str, least: usize| t.len() >= least && full.starts_with(&t);
            if !a.option() || is("-command", 2) {
                n += usize::from(a.option());
                break;
            }
            n += 1;
            if t == "-ec" || is("-encodedcommand", 2) {
                return self.vague("an encoded command", at);
            }
            if is("-file", 2) {
                let names = self.files(&args[n..], at);
                return self.used.extend(names);
            }
            if t == "-wd" || is("-workingdirectory", 3) {
                own.cwd = None;
            }
            let takes = t == "-ep"
                || t == "-wd"
                || is("-executionpolicy", 3)
                || is("-version", 2)
                || is("-workingdirectory", 2)
                || is("-windowstyle", 2)
                || is("-outputformat", 2)
                || is("-inputformat", 3)
                || is("-configurationname", 4)
                || is("-psconsolefile", 2);
            n += usize::from(takes);
        }
        let rest = args.get(n..).unwrap_or(&[]);
        if rest.is_empty() || rest[0].text == "-" {
            let piped = at.piped.clone().unwrap_or_default();
            match piped.text() {
                Some(t) => self.inner(t, &mut own),
                None if piped.says => self.vague("what comes through the | into PowerShell", at),
                None => {}
            }
            return;
        }
        let text = together(rest);
        if rest.iter().all(Arg::known) {
            self.inner(&text, &mut own);
        } else if mentions(&text) || self.doubtful(rest, at) {
            self.vague(&text, at);
        }
    }

    /// The command of another shell.
    fn inner(&mut self, text: &str, own: &mut State) {
        let (calm, was) = (
            std::mem::take(&mut self.calm),
            std::mem::take(&mut self.forked),
        );
        self.again(text, own);
        let ok = self.ok.filter(|_| !self.forked);
        (self.calm, self.forked) = (calm, was);
        self.traps(own);
        self.ok = ok;
    }

    /// The files in these words, as names from the folder of the task.
    fn files(&self, args: &[Arg], at: &State) -> Vec<String> {
        let names = args.iter().filter(|a| a.known() && !a.option());
        names
            .filter(|a| !a.text.is_empty() && a.text.len() < 1000)
            .filter_map(|a| self.path(&a.text, at))
            .map(|p| low(&p))
            .collect()
    }

    /// None: it depends on where the command is, and nobody knows that.
    fn path(&self, text: &str, at: &State) -> Option<String> {
        let path = self.named(text, at)?;
        Some(match at.power() {
            true => path,
            false => self.up(path),
        })
    }

    /// As it's written, so with `..` in it.
    fn named(&self, text: &str, at: &State) -> Option<String> {
        match &at.cwd {
            Some(c) => Some(join(c, text, at.shell, self.world)),
            None if from_top(text, at.shell) => Some(join("", text, at.shell, self.world)),
            None => None,
        }
    }

    /// `link/../a` is next to what the link leads to, and not next to the link.
    fn up(&self, path: String) -> String {
        if network(&path) || !path.split('/').any(|p| p == "..") {
            return path;
        }
        let mut all: Vec<String> = vec![];
        for p in path.split('/') {
            let before = all.join("/");
            let last = all.last().map_or("", String::as_str);
            if p != ".."
                || ["", "..", "~"].contains(&last)
                || last.ends_with(':')
                || before.contains(['*', '?'])
            {
                // `./~` isn't the home folder.
                if p != "." || all.is_empty() && path.starts_with("./~") {
                    all.push(p.into());
                }
                continue;
            }
            if let Some(real) = self.world.real(&before) {
                all = real.split('/').map(String::from).collect();
            }
            all.pop();
        }
        all.join("/")
    }

    /// Whether an earlier part of the command takes this away.
    fn removed(&self, path: &str, folders: bool) -> bool {
        let path = low(path);
        let in_it = |d: &str| {
            let d = low(d);
            path == d || path.starts_with(&format!("{d}/")) || d.is_empty() || like(&d, &path, true)
        };
        self.out
            .paths
            .iter()
            .any(|d| (d.deep || !folders) && in_it(&d.path))
            || self
                .out
                .finds
                .iter()
                .any(|f| (f.deep || !folders) && in_it(&f.root))
            || self.moved.iter().any(|(_, from)| match from {
                Was::Path(p) => in_it(p),
                Was::Found(f) => in_it(&f.root),
                Was::Unknown(..) => true,
            })
    }

    /// Whether the command itself can have made it, so it isn't there yet.
    fn made(&self, text: &str) -> bool {
        let text = text.replace('\\', "/").to_lowercase();
        let first = text
            .split('/')
            .find(|p| !p.is_empty() && !p.starts_with('.'));
        first.is_some_and(|f| self.words.iter().any(|n| n.contains(f)))
    }

    /// Whether this is there, and is a folder. The outer None: nobody can know that now.
    fn there(&self, a: &Arg, at: &State) -> Option<Option<bool>> {
        if !a.known() || a.glob || a.text.is_empty() || a.text.contains(['*', '?']) {
            return None;
        }
        let path = self.path(&a.text, at).filter(|p| !network(p))?;
        match self.world.folder(if path.is_empty() { "." } else { &path }) {
            None if self.made(&a.text) => None,
            Some(folder) if self.removed(&path, folder) => None,
            is => Some(is),
        }
    }

    /// `[ -f a ]`. None: only known once it ran.
    fn truth(&self, args: &[Arg], at: &State) -> Option<bool> {
        let args: Vec<&Arg> = args.iter().filter(|a| a.text != "]").collect();
        match args.as_slice() {
            [not, rest @ ..] if not.text == "!" && !rest.is_empty() => {
                let rest: Vec<Arg> = rest.iter().map(|a| (*a).clone()).collect();
                self.truth(&rest, at).map(|t| !t)
            }
            [op, a] => match op.text.as_str() {
                "-f" => Some(self.there(a, at)? == Some(false)),
                "-d" => Some(self.there(a, at)? == Some(true)),
                "-e" | "-r" => Some(self.there(a, at)?.is_some()),
                // It can be empty, or only for reading.
                "-s" | "-w" => Some(self.there(a, at)?.is_some()).filter(|is| !is),
                "-n" if a.known() => Some(!a.text.is_empty()),
                "-z" if a.known() => Some(a.text.is_empty()),
                _ => None,
            },
            [a, op, b] if a.known() && b.known() => {
                let star = a.text.contains(['*', '?']) || b.text.contains(['*', '?']);
                match op.text.as_str() {
                    "=" | "==" if !star => Some(a.text == b.text),
                    "!=" if !star => Some(a.text != b.text),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn goes(&mut self, name: &str, args: &[Arg], at: &mut State) {
        let was = at.cwd.clone();
        self.ok = Some(true);
        if name.starts_with("pop") {
            at.cwd = at.stack.pop().flatten();
            return;
        }
        let back = args.first().is_some_and(|a| a.text == "-");
        let to: Vec<&Arg> = args
            .iter()
            .filter(|a| !a.option() && a.text != "/d")
            .collect();
        let next = match to.as_slice() {
            _ if back => at.old.take(),
            [] => Some("~".into()),
            [a] if a.known() => {
                let next = self.named(&a.text, at).map(|n| straight(&n));
                let next = next.filter(|n| !a.glob && !n.contains(['*', '?']));
                let known = next.as_deref();
                let there = known.map(|n| match n.is_empty() {
                    true => Some(true),
                    false if network(n) => Some(true),
                    false => self.world.folder(n),
                });
                if matches!(there, Some(None | Some(false))) && !self.made(&a.text) {
                    // It stays where it is.
                    self.ok = Some(false);
                    return;
                }
                // Maybe it's gone by then.
                next.filter(|n| n.is_empty() || !self.removed(n, true))
            }
            _ => None,
        };
        if name.starts_with("push") {
            at.stack.push(was.clone());
        }
        at.cwd = next;
        at.old = was;
    }

    // ---------- what deletes

    fn add(&mut self, a: &Arg, deep: bool, at: &State) {
        let waits = at.waits();
        if a.one && !self.just_one(a, at) {
            // With more than one it's a name that nothing has.
            let under = match &a.found {
                Some(f) => Some(here(f.root.clone())),
                None => self.path(&a.text, at).map(|p| {
                    let star = p.find(['*', '?']).unwrap_or(p.len());
                    here(p[..star].rfind('/').map_or("", |n| &p[..=n]).into())
                }),
            };
            let text = format!("{}, maybe more than one name in one word", a.text);
            return self.out.unknown(&text, under);
        }
        if let Some(f) = &a.found {
            let root = low(&f.root);
            self.was_moved(&root);
            let f = Find {
                deep,
                waits: waits || f.waits || self.used.iter().any(|u| meets(u, &root)),
                ..f.clone()
            };
            if !self.out.finds.contains(&f) {
                self.out.finds.push(f);
            }
            return;
        }
        let made = a.new && a.hole.is_none() && !a.text.contains("..");
        if made {
            // `T=$(mktemp -d); mv a "$T"; rm -rf "$T"`
            self.was_moved("\0");
        }
        if made || a.text.is_empty() {
            return;
        }
        if a.star && a.glob {
            // One star that stands for names and one that is only a star.
            return self.out.unknown(&a.text, None);
        }
        if a.star {
            // Windows has no names with a star in it.
            if !cfg!(windows) {
                self.out.unknown(&a.text, None);
            }
            return;
        }
        if let Some(hole) = a.hole {
            // The folder that it's in, when that much is there.
            let ends = |c| c == '/' || c == '\\' && (cfg!(windows) || at.power());
            let folder = a.text[..hole].rfind(ends).map(|n| &a.text[..=n]);
            let under = folder.filter(|_| !a.new).and_then(|u| self.path(u, at));
            let under = under.or_else(|| at.cwd.clone().filter(|_| a.inside).map(here));
            let under = under.or_else(|| a.under.clone());
            return self.out.unknown(&a.text, under);
        }
        let Some(path) = self.path(&a.text, at).filter(|_| !a.new) else {
            return self.out.unknown(&a.text, None);
        };
        let mut globs = at.globs;
        let starred = !at.power() && path.contains(['*', '?']);
        if starred && globs.off {
            return;
        }
        if starred && globs.odd {
            let n = path.find(['*', '?']).unwrap_or(0);
            let folder = path[..n].rfind('/').map_or("", |n| &path[..=n]);
            return self.out.unknown(&a.text, Some(here(folder.into())));
        }
        let path = match path.is_empty() {
            // `rm -rf "$PWD"`: all that is in there goes, and the folder stays because the shell is in it.
            true if !at.power() => {
                globs.dots = true;
                "*".into()
            }
            true => ".".into(),
            false => path,
        };
        let name = low(&path);
        self.was_moved(&name);
        let waits = waits || self.used.iter().any(|u| meets(u, &name));
        self.out.paths.push(Del {
            path,
            deep,
            loose: at.power(),
            waits,
            globs,
        });
    }

    /// What the command itself moved to here goes too, also when it was moved twice.
    fn was_moved(&mut self, name: &str) {
        let (mut names, mut n) = (vec![name.to_string()], 0);
        let mut left = self.moved.clone();
        while let Some(name) = names.get(n).cloned() {
            n += 1;
            for (_, from) in left.extract_if(.., |(to, _)| meets(to, &name)) {
                match from {
                    Was::Path(path) => {
                        names.push(path.clone());
                        self.out.paths.push(Del {
                            path,
                            deep: true,
                            loose: true,
                            waits: true,
                            ..Del::default()
                        });
                    }
                    Was::Found(f) => {
                        names.push(low(&f.root));
                        self.out.finds.push(Find {
                            deep: true,
                            waits: true,
                            ..f
                        });
                    }
                    Was::Unknown(text, under) => self.out.unknown(&text, under),
                }
            }
        }
    }

    /// Whether this text of another command is no more than one name now.
    fn just_one(&self, a: &Arg, at: &State) -> bool {
        at.globs == Globs::default() && self.now(a, at).len() < 2
    }

    /// The names that this stands for now.
    fn now(&self, a: &Arg, at: &State) -> Vec<String> {
        match &a.found {
            Some(f) if !network(&f.root) => self.world.finds(f),
            None if a.glob => match self.path(&a.text, at).filter(|p| !network(p)) {
                Some(p) => self.world.fits(&p),
                None => vec![],
            },
            _ => vec![],
        }
    }

    /// Whether one of its names has such a letter. Then it falls apart into other names.
    fn breaks(&self, v: &Val, at: &State, signs: fn(char) -> bool) -> bool {
        let a = Arg::from(v.clone());
        let shown = a.found.as_ref().map_or(&a.text, |f| &f.shown);
        // Not the folder of the task itself: that isn't in what is written.
        let place = low(&self.path(&a.text, at).unwrap_or_default());
        // One that an earlier part of the command makes.
        let new = |w: &String| {
            let name = self.path(w, at).map(|p| low(&p));
            w.contains(signs) && name.is_some_and(|n| meets(&place, &n))
        };
        shown.contains(signs)
            || self.now(&a, at).iter().any(|n| n.contains(signs))
            || self.words.iter().any(new)
    }

    /// `rm -rf a`
    fn unix(&mut self, args: &[Arg], at: &State) {
        let (mut names, mut all, mut deep) = (false, vec![], false);
        for a in args {
            if !names && a.text == "--" {
                names = true;
            } else if names || !a.option() {
                all.push(a);
            } else {
                if ["--help", "--version"].contains(&a.text.as_str()) {
                    return;
                }
                deep |= a.text.starts_with("--r")
                    || !a.text.starts_with("--") && a.text.contains(['r', 'R']);
            }
        }
        for a in all {
            // It never takes these two.
            let last = a.text.trim_end_matches('/').rsplit('/').next();
            if a.known() && matches!(last, Some("." | "..")) {
                continue;
            }
            self.add(a, deep, at);
        }
    }

    fn git(&mut self, args: &[Arg], at: &State) {
        let (mut args, mut own) = (args, at.clone());
        while let Some(a) = args.first().filter(|a| a.text.starts_with('-')) {
            let value = ["-C", "-c", "--git-dir", "--work-tree"].contains(&a.text.as_str());
            if a.text == "-C" {
                let to = args.get(1).filter(|a| a.known());
                own.cwd = to.and_then(|a| self.path(&a.text, &own));
            } else if a.text.starts_with("--work-tree") {
                own.cwd = None;
            }
            args = args.get(1 + usize::from(value)..).unwrap_or(&[]);
        }
        let Some((sub, args)) = args.split_first() else {
            return;
        };
        let long = |t: &str| args.iter().any(|a| a.text == t);
        let short = |c: char| {
            let mut all = args.iter().map(|a| a.text.as_str());
            all.any(|t| t.starts_with('-') && !t.starts_with("--") && t.contains(c))
        };
        match sub.text.as_str() {
            "rm" if !long("--cached") && !long("--dry-run") && !short('n') => {
                self.unix(args, &own);
            }
            "clean" => {
                // With -i it asks about each file, and nobody is there to answer.
                let no = short('n') || long("--dry-run") || short('i') || long("--interactive");
                if no || !(short('f') || long("--force")) {
                    return;
                }
                match own.cwd.filter(|_| args.iter().all(Arg::known)) {
                    Some(c) => self.out.cleans.push(Clean {
                        folder: c.trim_end_matches('/').into(),
                        args: args.iter().map(|a| a.text.clone()).collect(),
                        waits: at.waits(),
                    }),
                    None => self.out.unknown("git clean", None),
                }
            }
            // Only with this Git takes a folder where something isn't saved in a commit.
            "worktree"
                if args.first().is_some_and(|a| a.text == "remove")
                    && (short('f') || args.iter().any(|a| a.text.starts_with("--f"))) =>
            {
                for a in args[1..].iter().filter(|a| !a.option()) {
                    let end = !whole(&a.text) && !a.text.starts_with('.');
                    match end && self.there(a, &own) == Some(None) {
                        // The end of a path is enough for Git: `blue` can be `../shop/blue`.
                        true => self.out.unknown(&a.text, None),
                        false => self.add(a, true, &own),
                    }
                }
            }
            // These look at what is in Git, also when the file itself is gone.
            "log" | "show" | "status" | "diff" | "branch" | "rev-parse" | "fetch" => {}
            _ => {
                let names = self.files(args, &own);
                self.used.extend(names);
            }
        }
    }

    /// `find old -name '*.log' -delete`: every thing that it does, and with which files. None: it looks at something that
    /// isn't read here.
    fn finds(&self, args: &[Arg], at: &State) -> Option<Vec<(Vec<Find>, Does)>> {
        let mut args = args;
        let mut through = false;
        while let Some(a) = args
            .first()
            .filter(|a| ["-H", "-P"].contains(&a.text.as_str()))
        {
            through = a.text == "-H";
            args = &args[1..];
        }
        let (roots, tests) = args.split_at(tests_from(args));
        let fills = |p: &str| match &at.cwd {
            Some(_) => self
                .path(p, at)
                .is_some_and(|p| !network(&p) && !self.world.fits(&p).is_empty()),
            None => true,
        };
        let asked = finds::read(tests, &fills)?;
        let dot = [Arg::is(".")];
        let roots = if roots.is_empty() { &dot[..] } else { roots };
        let mut all = vec![];
        for (n, does) in asked.does.iter().enumerate() {
            let mut found = vec![];
            for r in roots.iter().filter(|r| !r.new) {
                if !r.known() || r.star {
                    return None;
                }
                let root = self.path(&r.text, at)?;
                found.push(Find {
                    through: through || r.text.ends_with('/'),
                    root: match root.trim_end_matches('/') {
                        "" => here(root),
                        short if short.ends_with(':') => root,
                        short => short.into(),
                    },
                    shown: r.text.clone(),
                    min: asked.min,
                    max: asked.max,
                    waits: asked.maybe,
                    rule: Some((asked.rule.clone(), n)),
                    ..Find::default()
                });
            }
            all.push((found, does.clone()));
        }
        Some(all)
    }

    fn find(&mut self, args: &[Arg], at: &State) {
        let text = format!("find {}", together(args));
        let Some(all) = self.finds(args, at) else {
            if mentions(&text) {
                // It's all in the folders where it looks.
                let roots = &args[..tests_from(args)];
                for r in roots {
                    let under = Some(r)
                        .filter(|r| r.known())
                        .and_then(|r| self.path(&r.text, at));
                    self.out.unknown(&text, under.map(here));
                }
                // With -L it goes through every link, so it can come anywhere.
                if args.iter().any(|a| a.text == "-L" || a.text == "-follow") {
                    self.out.unknown(&text, None);
                } else if roots.is_empty() {
                    self.vague(&text, at);
                }
            }
            return;
        };
        for (found, does) in all {
            match does {
                Does::Delete => {
                    for f in found {
                        self.add(&Val::Found(f).into(), false, at);
                    }
                }
                Does::Runs(words, each) => {
                    let one = found.len() == 1;
                    let near = found.first().map(|f| f.root.clone()).filter(|_| one);
                    let found = found.into_iter().map(Val::Found).collect();
                    self.each(&words, "{}", Some(found), each, near, at);
                }
                Does::Print | Does::Other => {}
            }
        }
    }

    fn xargs(&mut self, args: &[Arg], at: &State) {
        let takes = said::takes(args);
        let words = &args[takes.words..];
        let piped = at.piped.clone().unwrap_or_default();
        let (says, near) = (piped.says, piped.near.clone());
        // Spaces and quotes mean something to it, and a name with one falls apart. A piece is still a name in this folder.
        let signs: fn(char) -> bool = match takes.mark {
            Some(_) => |c| "'\"\\".contains(c),
            None => |c| c.is_whitespace() || "'\"\\".contains(c),
        };
        let all_in = piped.vals.as_ref().is_some_and(|v| v.iter().all(names_in));
        let near = near.or_else(|| at.cwd.clone().filter(|_| all_in).map(here));
        let found = piped.sure().filter(|_| !takes.odd).and_then(|all| {
            let cut = |v| match v {
                Val::Text(t) => {
                    let names = said::cut(&t, &takes)?;
                    Some(names.into_iter().map(Val::Is).collect())
                }
                v if takes.cut.is_none() && self.breaks(&v, at, signs) => None,
                v => Some(vec![v]),
            };
            let all: Option<Vec<Vec<Val>>> = all.into_iter().map(cut).collect();
            Some(all?.concat())
        });
        let mark = takes.mark.clone().unwrap_or("\0".into());
        let runs = words
            .first()
            .is_some_and(|w| w.text.contains(&mark) || SHELLS.contains(&program(&w.text).as_str()));
        if found.is_none() && says && runs {
            return self.vague(&format!("xargs {}", together(words)), at);
        }
        self.each(words, &mark, found, takes.single, near, at);
    }

    /// A program that gets names from another one. `mark` stands for the name. `single`: it runs again for every name.
    fn each(
        &mut self,
        words: &[Arg],
        mark: &str,
        found: Option<Vec<Val>>,
        single: bool,
        near: Option<String>,
        at: &State,
    ) {
        let mut own = at.clone();
        own.piped = None;
        let around = words
            .iter()
            .any(|w| w.text != mark && w.text.contains(mark));
        let exact = |all: &[Val]| all.iter().all(|v| matches!(v, Val::Is(_)));
        let Some(found) = found.filter(|f| !around || exact(f)) else {
            return self.each_unknown(words, mark, near, &mut own);
        };
        // A name with something around it: `rm raw/{}`, `sh -c 'rm {}'`.
        if around {
            for v in &found {
                let Val::Is(name) = v else { continue };
                let one = |w: &Arg| Arg {
                    text: w.text.replace(mark, name),
                    ..w.clone()
                };
                let all: Vec<Arg> = words.iter().map(one).collect();
                self.turn(&all, true, &mut own.clone());
            }
            return;
        }
        let marked = words.iter().any(|w| w.text == mark);
        let found: Vec<Arg> = found.into_iter().map(|v| literal(v, at.power())).collect();
        let with = |names: &[Arg]| {
            let mut all: Vec<Arg> = vec![];
            for w in words {
                match w.text == mark {
                    true => all.extend(names.iter().cloned()),
                    false => all.push(w.clone()),
                }
            }
            if !marked {
                all.extend(names.iter().cloned());
            }
            all
        };
        // Each in its own turn, or a script that asks for `$1` would only see the first.
        if single && found.len() > 1 && found.len() <= MANY {
            for f in &found {
                self.turn(&with(std::slice::from_ref(f)), true, &mut own.clone());
            }
            return;
        }
        self.turn(&with(&found), single, &mut own);
    }

    /// The names are only known once it runs. If it deletes them, they're somewhere in `near`.
    fn each_unknown(&mut self, words: &[Arg], mark: &str, near: Option<String>, own: &mut State) {
        let text = format!(
            "{} with names that come from another command",
            together(words)
        );
        let shell = words
            .iter()
            .any(|w| SHELLS.contains(&program(&w.text).as_str()));
        let name = || Arg {
            text: text.clone(),
            hole: Some(0),
            ..Arg::default()
        };
        let mut all: Vec<Arg> = vec![];
        for w in words {
            all.push(match w.text.find(mark) {
                Some(_) if w.text == mark => name(),
                Some(_) if shell => Arg {
                    text: w.text.replace(mark, "$a_name"),
                    ..w.clone()
                },
                Some(n) => Arg {
                    hole: Some(n),
                    ..w.clone()
                },
                None => w.clone(),
            });
        }
        if !words.iter().any(|w| w.text.contains(mark)) {
            all.push(name());
        }
        let n = self.out.unread.len();
        self.turn(&all, true, own);
        for u in &mut self.out.unread[n..] {
            u.under = u.under.take().or(near.clone());
        }
    }

    fn turn(&mut self, all: &[Arg], single: bool, own: &mut State) {
        self.steps += 1;
        if self.deep >= DEEP || self.steps > STEPS {
            return self.out.unknown("a loop that is too long to follow", None);
        }
        self.deep += 1;
        let was = std::mem::replace(&mut self.single, single);
        self.run(all, &[], own);
        self.single = was;
        self.deep -= 1;
    }

    /// `del a b & rd /s /q c` of cmd.
    fn cmd(&mut self, args: &[Arg], at: &State) {
        let quote = |a: &Arg| match args.len() > 1 && a.text.contains(' ') {
            true => format!("\"{}\"", a.text),
            false => a.text.clone(),
        };
        let text = args.iter().map(quote).collect::<Vec<_>>().join(" ");
        let text = without_carets(&text);
        if !power::acts(&text) && !self.doubtful(args, at) {
            let names = self.files(args, at);
            return self.used.extend(names);
        }
        if !args.iter().all(Arg::known) {
            return self.vague(&text, at);
        }
        let mut own = State {
            shell: Shell::PowerShell,
            piped: None,
            ..at.clone()
        };
        let ways = text.split("||").enumerate();
        let pieces = ways.flat_map(|(n, way)| cmd_pieces(way).into_iter().map(move |p| (n, p)));
        for (way, one) in pieces {
            // Behind `||` it only runs when the one before it didn't work.
            own.maybe |= way > 0;
            let words = cmd_words(&one).unwrap_or_default();
            let mut words = &words[..];
            // `if exist a del a`
            if words.first().is_some_and(|w| w.eq_ignore_ascii_case("if")) {
                let not = words.get(1).is_some_and(|w| w.eq_ignore_ascii_case("not"));
                let n = 1 + usize::from(not);
                let exist = words
                    .get(n)
                    .is_some_and(|w| w.eq_ignore_ascii_case("exist"));
                let there = words
                    .get(n + 1)
                    .filter(|_| exist)
                    .and_then(|w| self.there(&Arg::is(w), &own));
                // With a `(` behind it, or an `else`, it's about what comes after this too.
                let blocks = text.contains('(') || on_word(&text, "else");
                match there.map(|t| t.is_some() != not) {
                    Some(false) if !blocks => break,
                    Some(true) if !blocks => {}
                    _ => own.maybe = true,
                }
                words = words.get(n + 2..).filter(|_| exist).unwrap_or(&[]);
            }
            let Some((name, rest)) = words.split_first() else {
                if mentions(&one) {
                    self.vague(&one, &own);
                }
                continue;
            };
            let name = name.trim_start_matches('@').to_lowercase();
            let on = |s: &str| rest.iter().any(|w| w.eq_ignore_ascii_case(s));
            match name.as_str() {
                "del" | "erase" | "rd" | "rmdir" => {
                    let folder = name.starts_with('r');
                    // Without it only an empty folder goes.
                    if folder && !on("/s") {
                        continue;
                    }
                    // `/a:h` is only about some of them.
                    let some = |w: &String| w.to_lowercase().starts_with("/a");
                    let mut own = own.clone();
                    own.maybe |= rest.iter().any(some);
                    for w in rest.iter().filter(|w| !w.starts_with('/')) {
                        match self.cmd_name(w, &own) {
                            Some(text) => self.cmd_deletes(&text, folder, on("/s"), &own),
                            None => self.out.unknown(&one, None),
                        }
                    }
                }
                "cd" | "chdir" | "pushd" | "popd" => {
                    let args: Vec<Arg> = rest.iter().map(|w| Arg::is(w)).collect();
                    self.goes(&name, &args, &mut own);
                }
                "echo" | "rem" | "timeout" | "echo." => {}
                "mklink" => {
                    let to = rest.iter().find(|w| !w.starts_with('/'));
                    let to = to.and_then(|w| self.cmd_name(w, &own));
                    self.links(to.map(|t| Arg::is(&t)).as_ref(), &own);
                }
                "move" | "ren" | "rename" => {
                    let names = rest.iter().filter(|w| !w.starts_with('/'));
                    let names: Option<Vec<Arg>> = names
                        .map(|w| self.cmd_name(w, &own).map(|t| Arg::is(&t)))
                        .collect();
                    let Some(mut from) = names else {
                        let one = Was::Unknown(one.clone(), None);
                        self.moved.push((String::new(), one));
                        continue;
                    };
                    let mut to = from.pop();
                    if name.starts_with('r')
                        && let (Some(to), Some(from)) = (&mut to, from.first())
                        && let Some(n) = from.text.rfind(['/', '\\'])
                    {
                        to.text.insert_str(0, &from.text[..=n]);
                    }
                    self.went(from, to.as_ref(), &own);
                }
                _ if mentions(&one) => self.vague(&one, &own),
                _ => {
                    let args: Vec<Arg> = rest.iter().map(|w| Arg::is(w)).collect();
                    let names = self.files(&args, &own);
                    self.used.extend(names);
                }
            }
        }
        self.ok = None;
    }

    fn cmd_deletes(&mut self, text: &str, folder: bool, under: bool, at: &State) {
        if folder {
            return self.add(&Arg::is(text), true, at);
        }
        let text = text.trim_end_matches(['/', '\\']);
        // `del old` is about the files in that folder.
        let is = self.there(&Arg::is(text), at).flatten() == Some(true);
        let text = match is {
            true => format!("{text}/*"),
            false => text.to_string(),
        };
        if !under {
            for text in power::short_too(&text) {
                self.add(&Arg::is(&text), false, at);
            }
            return;
        }
        // With /s it looks for the name in every folder under it too.
        let (root, name) = text.rsplit_once(['/', '\\']).unwrap_or(("", &text));
        match self.path(root, at).filter(|r| !r.contains(['*', '?'])) {
            Some(root) => {
                let found = Find {
                    root,
                    names: match name {
                        "*" | "*.*" => vec![],
                        name => power::short_too(name),
                    },
                    kind: Some('f'),
                    max: usize::MAX,
                    through: true,
                    ..Find::default()
                };
                self.add(&Val::Found(found).into(), false, at);
            }
            None => self.out.unknown(&text, None),
        }
    }

    /// `%TEMP%\a`. None: it has something that isn't known.
    fn cmd_name(&self, w: &str, at: &State) -> Option<String> {
        if w.contains(['!', '^']) || w.matches('%').count() % 2 == 1 {
            return None;
        }
        let mut all = String::new();
        for (n, part) in w.split('%').enumerate() {
            match n % 2 {
                0 => all += part,
                _ if part.eq_ignore_ascii_case("cd") => {
                    all.push(TOP);
                    all += at.cwd.as_deref()?;
                }
                _ => all += &self.env_now(part, at)?,
            }
        }
        Some(all)
    }

    // ---------- what words stand for

    fn env(&self, name: &str) -> Option<String> {
        const KNOWN: [&str; 6] = [
            "TEMP",
            "TMP",
            "TMPDIR",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
        ];
        let name = name.to_uppercase();
        KNOWN
            .contains(&name.as_str())
            .then(|| self.world.env(&name))?
    }

    fn var(&self, name: &str, at: &State) -> Option<Vec<Val>> {
        if let Some(v) = at.vars.get(name) {
            return v.clone();
        }
        let is = |t: String| Some(vec![Val::Is(t)]);
        match name {
            "$" | "RANDOM" | "BASHPID" if !at.power() => Some(vec![Val::New]),
            "PWD" | "pwd" => is(format!("{TOP}{}", at.cwd.as_deref()?)),
            "HOME" | "home" => is("~".into()),
            "null" if at.power() => is(String::new()),
            "true" | "false" if at.power() => is(name.into()),
            _ => is(self.env(match at.power() {
                true => name.strip_prefix("env:")?,
                false => name,
            })?),
        }
    }

    /// `${name:-other}`
    fn or(&mut self, name: &str, other: &[Part], at: &State) -> Option<Vec<Val>> {
        let empty = |v: &[Val]| v.iter().all(|v| *v == Val::Is(String::new()));
        let more = match at.vars.get(name) {
            Some(None) => return None,
            Some(Some(v)) if !empty(v) => return Some(v.clone()),
            Some(Some(_)) => None,
            None => match self.var(name, at) {
                Some(v) => return Some(v),
                None if self.world.env(name).is_some() => return None,
                // The shell of the agent can have one that Savrion doesn't see. Then it's most likely a name in the folder.
                None => Some(Val::Inside),
            },
        };
        let mut all = self.values(&[other.to_vec()], at)?;
        all.extend(more);
        Some(all)
    }

    /// What another command wrote, in a word. `alone`: nothing else is in that word.
    fn told(&self, all: Vec<Val>, quoted: bool, alone: bool, at: &State) -> Option<Vec<Val>> {
        if !alone || quoted {
            return alone.then_some(all);
        }
        let one = |v| match v {
            Val::Out(inner) => inner,
            v => vec![v],
        };
        self.split(all.into_iter().flat_map(one).collect(), at)
    }

    /// Names in a word without quotes. Bash cuts those at their spaces, or where `IFS` says.
    fn split(&self, all: Vec<Val>, at: &State) -> Option<Vec<Val>> {
        let lines = match at.vars.get("IFS") {
            None => false,
            Some(Some(v)) if *v == [Val::Is("\n".into())] => true,
            _ => return None,
        };
        let one = |v: &Val| match v {
            Val::Glob(_) | Val::Found(_) => self.breaks(v, at, char::is_whitespace),
            _ => false,
        };
        match !lines && all.iter().any(one) {
            false => Some(all),
            // Every piece is still the name of something in this folder.
            true => all.iter().all(names_in).then(|| vec![Val::Inside]),
        }
    }

    /// None: one of them isn't known.
    fn values(&mut self, words: &[Vec<Part>], at: &State) -> Option<Vec<Val>> {
        if at.power() {
            // `foreach ($f in Get-ChildItem old)`
            if let Some(Part::Text(t, false)) = words.first().and_then(|w| w.first())
                && t.starts_with(|c: char| c.is_alphabetic())
            {
                return self.gives(&Node::One(Words::of(words.to_vec())), at);
            }
            // `1..3`
            if let [word] = words
                && let [Part::Text(t, false)] = &word[..]
                && let Some(all) = power::range(t)
            {
                return Some(all);
            }
            // `'a' + $b`, `$a -replace 'b'`
            let sum = |w: &Vec<Part>| matches!(w.first(), Some(Part::Text(t, false)) if t.starts_with(['-', '+', '*', '%', '=']));
            if words.iter().any(sum) {
                return self.sum(words, at);
            }
        }
        let mut all = vec![];
        for w in words {
            for a in self.arg(w, at) {
                if a.hole.is_some() && a.inside && all.len() <= MANY {
                    all.push(Val::Inside);
                    continue;
                }
                if let (Some(folder), true) = (&a.under, all.len() <= MANY) {
                    all.push(Val::Under(folder.clone()));
                    continue;
                }
                if a.hole.is_some() || all.len() > MANY || a.star && a.glob {
                    return None;
                }
                let one = a.one;
                let v = match a.found {
                    Some(f) => Val::Found(f),
                    None if a.new && a.text.contains("..") => return None,
                    None if a.new => Val::New,
                    None if a.glob => Val::Glob(a.text),
                    None => Val::Is(a.text),
                };
                all.push(if one { Val::Out(vec![v]) } else { v });
            }
        }
        Some(all)
    }

    /// What `$( … )` becomes.
    fn becomes(&mut self, text: &str, at: &State) -> Option<Vec<Val>> {
        self.steps += 1;
        if self.deep >= DEEP || self.steps > STEPS {
            return None;
        }
        let (list, below) = parts(text, at.shell).ok()?;
        self.chain(&list, &below, at)
    }

    fn chain(&mut self, list: &List, below: &[String], at: &State) -> Option<Vec<Val>> {
        self.deep += 1;
        let (mut own, mut got, mut near) = (at.clone(), None, None);
        own.piped = None;
        // PowerShell gives what all of them give.
        let mut more: Option<Vec<Val>> = Some(vec![]);
        for (n, (node, join)) in list.iter().enumerate() {
            let last = n + 1 == list.len();
            if !last && *join != Join::Pipe && !at.power() {
                (got, near) = (None, None);
                break;
            }
            let gives = self.passes(node, &own, below);
            near = gives.near.clone();
            got = gives.clone().sure();
            own.piped = Some(gives);
            if !last && *join != Join::Pipe {
                more = more.zip(got.take()).map(|(a, b)| [a, b].concat());
                own.piped = None;
            }
        }
        got = more.zip(got).map(|(a, b)| [a, b].concat());
        self.deep -= 1;
        // What is at the end of the last line doesn't count.
        let plain = |v| match v {
            Val::Text(t) => Val::Is(t.trim_end_matches('\n').into()),
            v => v,
        };
        let Some(all) = got else {
            return near.filter(|_| !at.power()).map(|_| vec![Val::Inside]);
        };
        let all: Vec<Val> = all.into_iter().map(plain).collect();
        if at.power()
            || matches!(
                all.as_slice(),
                [] | [Val::Is(_) | Val::New | Val::Out(_) | Val::Inside]
            )
        {
            return Some(all);
        }
        // All of it is one text, with each name on its own line.
        let names = all.iter().map(|v| match v {
            Val::Is(t) => Some(t.as_str()),
            _ => None,
        });
        Some(vec![match names.collect::<Option<Vec<_>>>() {
            Some(names) => Val::Is(names.join("\n")),
            None => Val::Out(all),
        }])
    }

    /// What a command writes, for `$( … )` and `|`. None: only known once it ran.
    fn gives(&mut self, node: &Node, at: &State) -> Option<Vec<Val>> {
        let words = match node {
            Node::One(w) => &w.all,
            Node::Same(list) if list.len() == 1 => return self.gives(&list[0].0, at),
            Node::Same(list) if at.power() && self.deep < DEEP => {
                return self.chain(list, &[], at);
            }
            _ => return None,
        };
        let command = |c: char| c.is_alphabetic() || "%?.".contains(c);
        let named =
            matches!(words.first()?.first()?, Part::Text(t, false) if t.starts_with(command));
        if at.power() && !named {
            // `'a', 'b'`
            return self.values(words, at);
        }
        let args: Vec<Arg> = words.iter().flat_map(|w| self.arg(w, at)).collect();
        let (first, args) = args.split_first()?;
        let one = |a: &Arg| {
            if a.star && a.glob {
                return None;
            }
            if let Some(f) = &a.found {
                return a.one.then(|| Val::Found(f.clone()));
            }
            a.known().then(|| match a.glob {
                true => Val::Glob(a.text.clone()),
                false => Val::Is(a.text.clone()),
            })
        };
        // Next to each other, the last name of one and the first of the other are on one line.
        if !at.power()
            && args.iter().any(|a| a.one)
            && args.iter().filter(|a| !a.option()).count() > 1
            && !(first.text == "printf" && args[0].text == "%s\\n")
        {
            return None;
        }
        let plain = args.iter().all(|a| a.known() && !a.glob);
        let texts: Vec<&str> = args.iter().map(|a| a.text.as_str()).collect();
        let names = || args.iter().filter(|a| !a.option());
        let here = || Some(vec![Val::Is(format!("{TOP}{}", at.cwd.as_deref()?))]);
        if at.power() {
            return self.power_gives(words, first, args, at);
        }
        match first.text.as_str() {
            "pwd" => here(),
            "mktemp" => Some(vec![Val::New]),
            "date" if plain && said::this_second(&texts) => Some(vec![Val::New]),
            "cygpath" => Some(vec![one(args.last()?)?]),
            "readlink" if !args.iter().any(|a| a.text.starts_with('-')) => None,
            "realpath" | "readlink" => {
                let a = args.last().filter(|a| !a.glob && !a.option())?;
                let path = self.path(&a.text, at).filter(|p| !network(p))?;
                Some(vec![match self.world.real(&path) {
                    Some(real) => Val::Is(real),
                    None => one(a)?,
                }])
            }
            "git" => {
                let text: Vec<&str> = args.iter().map(|a| a.text.as_str()).collect();
                let top = || self.world.top(at.cwd.as_deref().filter(|c| !network(c))?);
                (text == ["rev-parse", "--show-toplevel"]).then(|| Some(vec![Val::Is(top()?)]))?
            }
            "echo" if plain => Some(vec![Val::Text(said::echo(&texts)?)]),
            "printf" if plain => Some(vec![Val::Text(said::printf(&texts)?)]),
            // With a star in it.
            "echo" => names().map(one).collect(),
            "printf" if ["%s\\n", "%s\\0", "%s ", "%s"].contains(texts.first()?) => {
                args[1..].iter().map(one).collect()
            }
            "cat" if args.iter().all(|a| a.text == "-") => at.found(),
            "tr" if texts == ["\\n", "\\0"] => {
                let lines = |v| match v {
                    Val::Text(t) => Val::Text(t.replace('\n', "\0")),
                    v => v,
                };
                Some(at.found()?.into_iter().map(lines).collect())
            }
            "ls" => {
                // Of a folder it gives only the last part of each name.
                let fine = |a: &Arg| {
                    a.text.contains(['*', '?']) || self.there(a, at).flatten() == Some(false)
                };
                (names().count() > 0 && names().all(fine)).then(|| names().map(one).collect())?
            }
            "find" => {
                let all = self.finds(args, at)?;
                let prints = all.iter().all(|(_, d)| matches!(d, Does::Print));
                let found = all.into_iter().flat_map(|(f, _)| f).map(Val::Found);
                prints.then(|| found.collect())
            }
            // The same names in another order.
            "sort" | "uniq" | "tac" if args.iter().all(Arg::option) => at.found(),
            _ => None,
        }
    }

    /// All words that this one becomes.
    fn arg(&mut self, word: &[Part], at: &State) -> Vec<Arg> {
        if at.power()
            && let Some(all) = self.net_value(word, at)
        {
            let next = word.last() == Some(&Part::Next);
            return all.into_iter().map(|a| Arg { next, ..a }).collect();
        }
        #[derive(Clone)]
        enum Sign {
            Is(char, bool),
            /// And whether it's surely a name in the folder where the command is.
            Hole(String, bool),
            New,
        }
        let some: Vec<&Part> = word
            .iter()
            .filter(|p| !matches!(p, Part::Text(t, _) if t.is_empty()) && **p != Part::Next)
            .collect();
        let power = at.power();
        // Then something else than a space stands between two names.
        let cuts = !power && at.vars.contains_key("IFS");
        let mut all: Vec<Vec<Sign>> = vec![vec![]];
        let mut under = None;
        for (n, part) in some.iter().enumerate() {
            let (found, quoted, name) = match part {
                Part::Next => continue,
                Part::Text(t, q) => {
                    for one in &mut all {
                        one.extend(t.chars().map(|c| Sign::Is(c, *q)));
                    }
                    continue;
                }
                Part::Var(name, q) => (self.var(name, at), *q, format!("${name}")),
                Part::Run(t) => (self.becomes(t, at), false, format!("$({t})")),
                Part::Told(t) => (self.becomes(t, at), true, format!("$({t})")),
                Part::Block(t) => (None, true, format!("{{{t}}}")),
                Part::Or(name, q, other) => (self.or(name, other, at), *q, format!("${name}")),
                Part::Odd | Part::Kill | Part::Moved | Part::Hash(_) | Part::List(_) => {
                    (None, true, "…".into())
                }
            };
            // `"a/${all[@]}"`: only the first gets what stands before it.
            let many = name.ends_with("@") || name.ends_with("@]") || name == "$*";
            let found = found.filter(|_| !many || some.len() == 1);
            let found = match found {
                Some(all) if all.iter().any(|v| matches!(v, Val::Out(_))) => {
                    self.told(all, quoted, some.len() == 1, at)
                }
                Some(all)
                    if !power
                        && matches!(part, Part::Var(_, false))
                        && all
                            .iter()
                            .any(|v| matches!(v, Val::Glob(_) | Val::Found(_))) =>
                {
                    self.split(all, at)
                }
                found => found,
            };
            let finds = |v: &Val| matches!(v, Val::Found(_) | Val::Out(_) | Val::Under(_));
            if let Some(found) = &found
                && some.len() == 1
                && found
                    .iter()
                    .any(|v| finds(v) || power && matches!(v, Val::Glob(_)))
            {
                let next = word.last() == Some(&Part::Next);
                let one = |v| Arg {
                    next,
                    ..literal(v, power)
                };
                return found.iter().cloned().map(one).collect();
            }
            // `"$($_.FullName)\*"`
            if let (0, Some([Val::Under(folder)])) = (n, found.as_deref()) {
                under = Some(folder.clone());
            }
            let plain = |t: &str| t.chars().all(|c| c.is_alphanumeric() || "/.".contains(c));
            let odd = |v: &Val| cuts && !quoted && matches!(v, Val::Is(t) if !plain(t));
            let found = found.filter(|v| !v.iter().any(|v| finds(v) || odd(v)));
            let vals: Vec<Vec<Sign>> = match found {
                None => vec![vec![Sign::Hole(name, false)]],
                Some(v) => v
                    .into_iter()
                    .flat_map(|v| match v {
                        // Without quotes Bash cuts it at its spaces.
                        Val::Is(t) if !quoted && !power && t.contains(char::is_whitespace) => {
                            t.split_whitespace().map(|t| Val::Is(t.into())).collect()
                        }
                        v => vec![v],
                    })
                    .map(|v| match v {
                        // A pattern that nobody filled in yet.
                        Val::Glob(t) => {
                            let signs = t.chars().map(|c| Sign::Is(c, !"*?".contains(c)));
                            signs.collect()
                        }
                        Val::Is(t) | Val::Text(t) => {
                            let signs = match (power, quoted) {
                                (true, _) => "*?",
                                (_, true) => "",
                                _ => "*?[",
                            };
                            t.chars().map(|c| Sign::Is(c, !signs.contains(c))).collect()
                        }
                        Val::Inside => vec![Sign::Hole(name.clone(), true)],
                        _ => vec![Sign::New],
                    })
                    .collect(),
            };
            // `x=$x$x`, again and again.
            let long = all.iter().chain(&vals).any(|v| v.len() > LONG);
            if long || all.len() * vals.len() > MANY {
                all = vec![vec![Sign::Hole("…".into(), false)]];
                continue;
            }
            all = all
                .iter()
                .flat_map(|a| vals.iter().map(move |v| [&a[..], &v[..]].concat()))
                .collect();
        }
        let quoted = matches!(word.first(), Some(Part::Text(_, true)))
            && !word.iter().any(|p| matches!(p, Part::Text(_, false)));
        let value = matches!(
            some.first(),
            Some(Part::Var(..) | Part::Or(..) | Part::Run(_) | Part::Told(_))
        );
        let next = word.last() == Some(&Part::Next);
        let mut args = vec![];
        for one in all {
            let mut a = Arg {
                quoted,
                next,
                inside: true,
                ..Arg::default()
            };
            // `~` only means something at the beginning and without quotes.
            if let (Some(Sign::Is('~', q)), false, false) = (one.first(), value, power) {
                let home = matches!(one.get(1), None | Some(Sign::Is('/' | '\\', _)));
                if *q {
                    a.text += if self.again { "" } else { "./" };
                } else if !home {
                    a.hole = Some(0);
                }
            }
            let (mut letters, mut holes) = (vec![], vec![]);
            for s in one {
                match s {
                    Sign::Is(c, q) => letters.push((c, q)),
                    Sign::New => a.new = true,
                    Sign::Hole(name, inside) => {
                        a.inside &= inside;
                        holes.push(name);
                        letters.push((HOLE, true));
                    }
                }
            }
            let ways = match power {
                true => vec![letters],
                false => braces(&letters, 0),
            };
            for way in ways {
                let (mut a, mut holes, mut open) = (a.clone(), holes.iter(), false);
                let known: String = way.iter().map(|l| l.0).filter(|c| *c != HOLE).collect();
                let first = way.first().map_or(' ', |l| l.0);
                let goes = known.contains("..") || known.contains(':');
                a.under = under.clone().filter(|_| !known.contains(".."));
                a.inside &= holes.len() > 0 && !goes && !['/', '~', '\\', TOP].contains(&first);
                for (c, q) in way {
                    if c == HOLE {
                        a.hole.get_or_insert(a.text.len());
                        a.text += holes.next().map_or("…", String::as_str);
                        continue;
                    }
                    a.star |= q && !power && "*?".contains(c);
                    a.glob |= !q && !power && "*?[".contains(c);
                    open |= c == '[' && !q && !power;
                    a.text.push(c);
                }
                if !open || a.hole.is_some() {
                    args.push(a);
                    continue;
                }
                match brackets(&a.text) {
                    Some(all) => args.extend(all.into_iter().map(|text| Arg { text, ..a.clone() })),
                    None => {
                        a.hole = a.text.find('[');
                        args.push(a);
                    }
                }
            }
        }
        args
    }
}

const SHELLS: [&str; 5] = ["bash", "sh", "zsh", "dash", "ksh"];

/// The folder itself has a name too.
fn here(path: String) -> String {
    if path.is_empty() { ".".into() } else { path }
}

fn together(all: &[Arg]) -> String {
    let all: Vec<&str> = all.iter().map(|a| a.text.as_str()).collect();
    all.join(" ")
}

/// `//s` of Git Bash is `/s`.
fn slashed(a: &Arg, power: bool) -> Arg {
    let rest = a.text.strip_prefix("//").filter(|_| !power);
    let one = rest.filter(|r| !r.is_empty() && !r.contains(['/', '\\']));
    let text = one.map_or(a.text.clone(), |r| format!("/{r}"));
    Arg { text, ..a.clone() }
}

/// A value as a word. In Bash a star in it is only a star, unless it's a pattern.
fn literal(v: Val, power: bool) -> Arg {
    let star = !power && matches!(&v, Val::Is(t) | Val::Text(t) if t.contains(['*', '?']));
    Arg {
        star,
        ..Arg::from(v)
    }
}

/// The words as values. None: one of them isn't known.
fn vals(all: &[Arg]) -> Option<Vec<Val>> {
    let one = |a: &Arg| {
        let v = match (&a.found, a.new, a.hole) {
            (Some(f), ..) => Val::Found(f.clone()),
            (_, true, None) => Val::New,
            (_, _, Some(_)) if a.inside => Val::Inside,
            (_, _, Some(_)) if a.under.is_some() => Val::Under(a.under.clone()?),
            (_, _, Some(_)) => return None,
            _ if a.glob && a.star => return None,
            _ if a.glob => Val::Glob(a.text.clone()),
            _ => Val::Is(a.text.clone()),
        };
        Some(if a.one { Val::Out(vec![v]) } else { v })
    };
    all.iter().map(one).collect()
}

/// Whether each of these is exactly one word.
fn single(all: &[Val]) -> bool {
    all.iter()
        .all(|v| matches!(v, Val::Is(_) | Val::New | Val::Out(_)))
}

/// A pattern or a search that stays in the folder where the command is.
fn names_in(v: &Val) -> bool {
    let text = match v {
        Val::Glob(t) | Val::Is(t) => t,
        Val::Found(f) => &f.shown,
        _ => return false,
    };
    !text.contains("..") && !whole(text) && !text.starts_with(['/', '~', TOP])
}

/// A variable has something else now, and nobody knows what.
fn forget(name: &str, at: &mut State) {
    let name = name.split('[').next().unwrap_or(name);
    at.vars.insert(name.into(), None);
    at.vars.insert(format!("{name}[@]"), None);
}

/// After a function or a block of PowerShell. What was set in there can have been meant for outside it too.
fn own_names(vars: HashMap<String, Option<Vec<Val>>>, list: &List, at: &mut State) {
    let mut names = vec![];
    changed(list, &mut names);
    at.vars = vars;
    names.iter().for_each(|n| forget(n, at));
}

/// `-m`, `-rm`, `--move`
fn zips(option: &str) -> bool {
    option == "--move" || !option.starts_with("--") && option.contains('m')
}

fn on_word(text: &str, word: &str) -> bool {
    text.split_whitespace()
        .any(|w| w.eq_ignore_ascii_case(word))
}

/// What `read` gets, one turn at a time.
fn lines(all: Vec<Val>) -> Vec<Val> {
    let cut = |v| match v {
        Val::Text(t) => t.lines().map(|l| Val::Is(l.trim().into())).collect(),
        v => vec![v],
    };
    all.into_iter().flat_map(cut).collect()
}

/// Where the folders of `find` end.
fn tests_from(args: &[Arg]) -> usize {
    let test = |a: &Arg| a.text.starts_with(['-', '(', '!', ',']) && a.hole != Some(0);
    args.iter().position(test).unwrap_or(args.len())
}

/// `shopt -s dotglob`
fn glob_option(name: &str, on: bool, at: &mut State) {
    match name {
        "dotglob" => at.globs.dots = on,
        "nocaseglob" => at.globs.any_case = on,
        "globstar" => at.globs.deep = on,
        "failglob" => at.globs.odd |= on,
        _ => {}
    }
}

/// Whether a text can be about files outside the folder where it runs.
fn leaves(text: &str) -> bool {
    let mut words = text.split(|c: char| c.is_whitespace() || "'\"`;|&<>()=,".contains(c));
    text.contains("..")
        || text.contains(['$', '%', '`', HOLE, TOP, '…'])
        || words.any(|w| {
            let b = w.as_bytes();
            w.starts_with('~')
                || w.starts_with("\\\\")
                || b.first() == Some(&b'/') && b.len() > 2 && b[1] != b'/'
                || b.len() > 1 && b[0].is_ascii_alphabetic() && b[1] == b':'
                || ["/", "cd", "pushd"].contains(&w)
        })
}

/// All that a command says as plain text.
fn spoken(node: &Node, below: &[String], all: &mut String) {
    let words = |words: &[Vec<Part>], all: &mut String| {
        for w in words {
            for p in w {
                let within = match p {
                    Part::Or(.., other) => &other[..],
                    p => std::slice::from_ref(p),
                };
                for p in within {
                    if let Part::Text(t, _)
                    | Part::Run(t)
                    | Part::Told(t)
                    | Part::Block(t)
                    | Part::Hash(t) = p
                    {
                        all.push_str(t);
                    }
                }
            }
            all.push(' ');
        }
    };
    match node {
        Node::One(w) => {
            words(&w.all, all);
            words(w.given.as_slice(), all);
            if let Some(t) = w.below.and_then(|n| below.get(n)) {
                all.push_str(t);
            }
        }
        Node::Set(_, w) => words(w, all),
        Node::Not(n) => spoken(n, below, all),
        Node::Own(l) | Node::Same(l) | Node::Scope(l) | Node::Def(_, l) => {
            l.iter().for_each(|(n, _)| spoken(n, below, all));
        }
        Node::For(_, of, l) => {
            words(of.as_deref().unwrap_or(&[]), all);
            l.iter().for_each(|(n, _)| spoken(n, below, all));
        }
        Node::While(a, b) => a.iter().chain(b).for_each(|(n, _)| spoken(n, below, all)),
        Node::Try(a, b, c) => {
            let each = a.iter().chain(b.iter().flatten()).chain(c);
            each.for_each(|(n, _)| spoken(n, below, all));
        }
        Node::If(looks, ways, _) => {
            let ways = ways.iter().flatten();
            looks
                .iter()
                .chain(ways)
                .for_each(|(n, _)| spoken(n, below, all));
        }
    }
}

/// For cmd `d^el` is `del`. In front of a sign, or between quotes, a `^` does say something.
fn without_carets(text: &str) -> String {
    let (mut all, mut quoted) = (String::new(), false);
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        quoted ^= c == '"';
        if c != '^' || quoted || !letters.peek().is_some_and(|c| c.is_alphanumeric()) {
            all.push(c);
        }
    }
    all
}

/// `//computer/folder`
fn network(path: &str) -> bool {
    path.starts_with("//")
}

fn low(path: &str) -> String {
    let low = path.trim_end_matches('/').to_lowercase();
    if low == "." { String::new() } else { low }
}

/// Whether one is the other, or is in it. Both small, and they can have a star.
fn meets(a: &str, b: &str) -> bool {
    let under = |a: &str, b: &str| {
        b.is_empty() || a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with('/'))
    };
    under(a, b) || under(b, a) || like(a, b, true) || like(b, a, true)
}

/// The name of a program, without its folder.
fn program(text: &str) -> String {
    let name = text.replace('\\', "/").to_lowercase();
    let name = name.rsplit('/').next().unwrap_or_default();
    let ends = [".exe", ".cmd", ".ps1"];
    let name = ends
        .iter()
        .find_map(|e| name.strip_suffix(e))
        .unwrap_or(name);
    // `npx rimraf@5 old`
    let short = name.split('@').next().filter(|n| !n.is_empty());
    short.unwrap_or(name).into()
}

/// `NAME=value` at the beginning of a word of Bash.
fn assigned(word: &[Part]) -> Option<(&str, &str)> {
    let Some(Part::Text(t, false)) = word.first() else {
        return None;
    };
    let (name, value) = t.split_once('=')?;
    let plain = name.strip_suffix('+').unwrap_or(name);
    // `name[0]=value`
    let plain = match plain.split_once('[') {
        Some((n, at)) if at.ends_with(']') => n,
        _ => plain,
    };
    let fine = !plain.is_empty()
        && !plain.starts_with(|c: char| c.is_ascii_digit())
        && plain.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    fine.then_some((name, value))
}

/// `read -r f` in what a loop looks at, and whether it has that `-r`.
fn reads(looks: &List) -> Option<(String, bool)> {
    let (Node::One(w), _) = looks.first()? else {
        return None;
    };
    let words: Vec<String> = w.all.iter().filter_map(|w| plain(w)).collect();
    let n = words.iter().position(|w| w == "read")?;
    let mut names = words[n + 1..]
        .iter()
        .filter(|w| !w.starts_with('-') && !w.is_empty());
    let name = names.next().filter(|_| names.next().is_none())?;
    // What is behind one of these letters belongs to it: `-dr` ends each name at an `r`.
    let raw = |w: &String| {
        let mut letters = w.strip_prefix('-').unwrap_or_default().chars();
        letters.find(|c| "radinNptuk".contains(*c)) == Some('r')
    };
    Some((name.clone(), words[n + 1..].iter().any(raw)))
}

/// The names of all variables that get another value in here.
fn changed(list: &List, names: &mut Vec<String>) {
    for (node, _) in list {
        match node {
            Node::One(w) => {
                let mut reads = false;
                for word in &w.all {
                    if let Some((name, _)) = assigned(word) {
                        names.push(name.trim_end_matches('+').into());
                    }
                    match word.first() {
                        Some(Part::Text(t, false)) if reads => names.push(t.clone()),
                        Some(Part::Text(t, false)) => {
                            reads = ["read", "mapfile", "unset"].contains(&t.as_str());
                        }
                        _ => {}
                    }
                }
                // `$x += 'a'`, `++$x`
                let sets = power::sets(&w.all).is_some();
                match w.all.first().map(|w| &w[..]) {
                    Some([Part::Var(name, false)]) if sets => names.push(name.clone()),
                    Some([Part::Text(t, false), Part::Var(name, false)])
                        if t == "++" || t == "--" =>
                    {
                        names.push(name.clone());
                    }
                    _ => {}
                }
                // Only PowerShell has these.
                let block = |p: &&Part| matches!(p, Part::Block(_) | Part::Hash(_));
                let blocks: Vec<Part> = w.all.iter().flatten().filter(block).cloned().collect();
                power::set_in(&[blocks], names);
            }
            Node::Set(name, _) => names.push(name.clone()),
            Node::Not(node) => changed(&vec![((**node).clone(), Join::Then)], names),
            Node::Own(l) | Node::Same(l) | Node::Scope(l) | Node::Def(_, l) => changed(l, names),
            Node::Try(a, b, c) => {
                changed(a, names);
                b.iter().for_each(|b| changed(b, names));
                changed(c, names);
            }
            Node::If(looks, ways, _) => {
                changed(looks, names);
                ways.iter().for_each(|w| changed(w, names));
            }
            Node::For(name, _, l) => {
                names.push(name.clone());
                changed(l, names);
            }
            Node::While(looks, l) => {
                changed(looks, names);
                changed(l, names);
            }
        }
    }
}

#[cfg(test)]
#[path = "gone_tests.rs"]
mod tests;
