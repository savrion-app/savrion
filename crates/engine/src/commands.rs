//! Reads a command of an agent before it runs: does it stay in the task's copy, and does it always mean the same?
//!
//! Automatic lets a command go when nothing here says why it shouldn't, and "always allow" is only offered for a command
//! that is read to the last letter. Nothing around the command stops it, so this is a good guard and not a wall: `npm
//! test` runs whatever the project's tests do. Everything this file doesn't know asks. When in doubt, leave it out.

use crate::files;
use agents::Place;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub mod found;
pub mod gone;
mod names;
mod parts;
pub mod plain;
mod words;
use words::{Join, UNREAD, Word, pieces};

/// The same text can be something else in another shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shell {
    Bash,
    PowerShell,
}

/// Why a step asks, in words for the user.
pub type Why = &'static str;

pub const OUTSIDE: Why = "It reaches files outside the task’s copy.";
pub const PLACE: Why = "Savrion can’t tell where this file is.";
pub const GIT: Why =
    "It’s about the settings of Git, where a program can be hidden that runs later.";
pub const KEYS: Why = "It’s about a file that can hold keys or passwords.";
pub const LATER: Why =
    "This kind of file can run by itself later, such as a hook, an editor setting or CI.";
pub const UNSEEN: Why = "Git leaves this file out, so you wouldn’t see it among the changes.";
pub const EXTRA: Why = "It asks for something extra that Savrion doesn’t know.";
const UNKNOWN: Why = "Savrion doesn’t know what this program does.";
const ARGS: Why = "Savrion doesn’t know what one of its options does.";
const INLINE: Why = "It runs code or a program that Savrion can’t read from here.";
const SHADOW: Why = "The copy has a program of its own with the same name.";
const INSTALL: Why = "It downloads and installs something new.";
const PUBLISH: Why = "It publishes something.";
const PUSH: Why = "It sends code to a server.";
pub const SENDS: Why = "It can send data over the internet or reach your accounts.";
const LOGIN: Why = "It uses your sign-in.";
const DATABASE: Why = "It can change a database.";
const DELETES: Why = "It deletes the whole project in the copy.";
const CLEANS: Why = "It can throw away work or change how Git works in the copy.";
const OTHERS: Why = "It starts or stops programs outside the task’s copy.";
const NO_SCRIPT: Why = "Savrion can’t find that script in package.json.";
const CHANGES: Why = "It changes files.";
const VARIES: Why = "What it does can be different each time.";
const PACKAGES: Why =
    "It runs scripts of other packages in the project, and Savrion doesn’t follow those.";
const IN_COPY: Why = "This program is in the copy, so the agent can change it.";

#[derive(Debug, Default, PartialEq)]
pub struct Reading {
    /// Why Automatic asks. None: as far as reading can tell it stays in the copy.
    pub risk: Option<Why>,
    /// Why it can't be allowed from now on.
    pub never: Option<Why>,
    /// Files from the top of the copy that decide what this command does, also the ones that aren't there.
    pub seals: BTreeSet<String>,
    /// What the script in package.json runs.
    pub runs: Option<String>,
    /// It runs the project's own code.
    pub code: bool,
    /// What this means where the task works in the user's own folder: it changes Git, it deletes more than one file, and
    /// the files it writes or deletes itself, from the top.
    pub git: bool,
    pub wide: bool,
    pub touches: BTreeSet<String>,
}

/// `folder`: where in the copy it begins. Empty: the top.
pub fn read(copy: &Path, command: &str, shell: Shell, folder: &str) -> Reading {
    let mut look = Look {
        copy,
        shell,
        cwd: String::new(),
        piped: false,
        out: Reading::default(),
    };
    let begin = look.path(folder).map(|f| look.cwd = f);
    if let Err(why) = begin.and_then(|()| look.all(command)) {
        (look.out.risk, look.out.never) = (Some(why), Some(why));
    }
    look.out
}

/// As Windows compares names: `ſ` and `ı` are `s` and `i` there too.
fn folded(path: &str) -> String {
    path.replace('\\', "/").to_uppercase().to_lowercase()
}

/// Names that hold keys, wherever they are.
pub fn keys(path: &str) -> bool {
    const ENDS: [&str; 6] = [".pem", ".key", ".pfx", ".p12", ".keystore", ".jks"];
    const BEGINS: [&str; 4] = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"];
    const NAMES: [&str; 14] = [
        ".npmrc",
        ".netrc",
        "_netrc",
        ".pypirc",
        ".git-credentials",
        ".ssh",
        ".aws",
        ".gnupg",
        ".docker",
        ".kube",
        "credentials",
        "credentials.json",
        ".credentials.json",
        "auth.json",
    ];
    folded(path).split('/').any(|n| {
        git::is_env(n)
            || ENDS.iter().any(|e| n.ends_with(e))
            || BEGINS.iter().any(|k| n.starts_with(k)) && !n.ends_with(".pub")
            || NAMES.contains(&n)
    })
}

/// A file that some program runs or obeys by itself: Git, an editor, CI, a package manager, or an agent that starts here.
pub fn runs_later(path: &str) -> bool {
    const FOLDERS: &str = " .git .github .gitlab .circleci .buildkite .husky .githooks .vscode .idea .vs .zed .fleet .cursor \
        .claude .codex .agents .devcontainer .yarn .cargo .mvn ";
    const FILES: &str = " .gitlab-ci.yml .travis.yml azure-pipelines.yml bitbucket-pipelines.yml jenkinsfile appveyor.yml \
        .drone.yml lefthook.yml lefthook.yaml .lefthook.yml lefthook-local.yml .pre-commit-config.yaml .gitattributes \
        .gitmodules .gitconfig .mcp.json claude.md claude.local.md agents.md agents.override.md gemini.md .cursorrules \
        .envrc .npmrc .yarnrc .yarnrc.yml .pnpmfile.cjs bunfig.toml .bashrc .bash_profile .profile .zshrc .exrc .nvimrc \
        .nvim.lua .vimrc mise.toml .mise.toml autorun.inf desktop.ini ";
    let listed =
        |list: &str, n: &str| !n.is_empty() && !n.contains(' ') && list.contains(&format!(" {n} "));
    let path = folded(path);
    let names: Vec<&str> = path.split('/').collect();
    let odd = |n: &&str| {
        // `VSCODE~1` is a short name that Windows gives.
        n.contains('~') && n.ends_with(|c: char| c.is_ascii_digit())
            || n.starts_with('.') && !n.is_ascii()
            || n.ends_with(['.', ' ']) && ![".", ".."].contains(n)
    };
    // `src/hooks` is normal in a web project, so only the one at the top counts.
    names[0] == "hooks"
        || names.iter().any(|n| listed(FOLDERS, n))
        || names.iter().any(odd)
        || names
            .last()
            .is_some_and(|n| listed(FILES, n) || n.ends_with(".code-workspace"))
}

/// Made by tools and left out by Git, so nobody reads a change in it before a merge.
pub fn unseen(path: &str) -> bool {
    let names = [
        "node_modules",
        ".venv",
        "venv",
        "site-packages",
        "__pycache__",
    ];
    folded(path).split('/').any(|n| names.contains(&n))
}

/// What the name or the text of a script gives away.
fn sends(text: &str) -> Option<Why> {
    const DATA: &str = " prisma drizzle migrate migration migrations db database psql mysql mongosh supabase knex sequelize ";
    const OUT: &str = " deploy release vercel netlify wrangler firebase heroku flyctl ssh scp sftp rsync curl wget gh aws gcloud \
        kubectl helm terraform pulumi stripe iwr irm sudo ngrok eas fastlane ";
    let words = text.split_whitespace().filter(|w| !w.starts_with('-'));
    let words: Vec<String> = words
        .flat_map(|w| w.split(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let has = |names: &str| words.iter().any(|w| names.contains(&format!(" {w} ")));
    if has(" publish changeset ") {
        Some(PUBLISH)
    } else if has(DATA) {
        Some(DATABASE)
    } else if has(" push ") {
        Some(PUSH)
    } else {
        has(OUT).then_some(SENDS)
    }
}

// ---------- what the words do

struct Look<'a> {
    copy: &'a Path,
    shell: Shell,
    /// The folder of the copy that the next program runs in. Empty: the top.
    cwd: String,
    /// It gets what the program before it gives.
    piped: bool,
    out: Reading,
}

type Fine = Result<(), Why>;

const PROGRAM_ENDS: [&str; 5] = ["exe", "cmd", "bat", "com", "ps1"];

/// `-abc` with only these letters, or a number such as `-20`.
fn short(option: &str, letters: &str) -> bool {
    option.strip_prefix('-').is_some_and(|o| {
        !o.is_empty() && o.chars().all(|c| c.is_ascii_digit() || letters.contains(c))
    })
}

/// Programs take the beginning of a long option for the whole one, so `--outp` counts as `--output`.
fn means(option: &str, names: &[&str]) -> bool {
    let name = option.split('=').next().unwrap_or(option);
    name.len() > 2 && name.starts_with("--") && names.iter().any(|n| n.starts_with(name))
}

/// If this word, or what comes after its `=`, is a place on another computer. Windows signs in there by itself at the first
/// look, whoever it is of. So also where it's only a text for the program that is read here.
fn elsewhere(word: &str) -> bool {
    let place = |w: &str| {
        let w = w.replace('\\', "/");
        let mut parts = w.strip_prefix("//").unwrap_or_default().split('/');
        let is =
            |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && !p.contains(char::is_whitespace));
        is(parts.next()) && is(parts.next())
    };
    place(word) || word.split_once('=').is_some_and(|(_, value)| place(value))
}

/// If one of the short options of Git in this word takes a file, starts a program or signs: `-aF<file>`.
fn names_file(sub: &str, option: &str) -> bool {
    if option.starts_with("--") {
        return false;
    }
    // Behind the first group the rest of the word is a text, or a file that is bad.
    let (texts, bad) = match sub {
        "commit" => ("mCcu", "FtSOxX"),
        "tag" | "stash" => ("m", "FOxX"),
        "grep" => ("e", "fFOxX"),
        "blame" => ("L", "SFOxX"),
        "ls-files" | "ls-tree" => ("", "FOxX"),
        _ => ("SGLmn", "FOxX"),
    };
    let mut letters = option[1..].chars().take_while(|c| !texts.contains(*c));
    letters.any(|c| bad.contains(c))
}

fn number(w: &str) -> bool {
    !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit())
}

fn is_option(w: &Word) -> bool {
    w.text.len() > 1 && w.text.starts_with('-') && w.text != "--"
}

/// Signs that cmd reads again, and npm starts everything with cmd.
fn for_cmd(words: &[Word]) -> bool {
    words.iter().any(|w| {
        w.text
            .contains(['%', '^', '&', '|', '<', '>', '"', '!', '\n'])
    })
}

impl Look<'_> {
    fn risk(&mut self, why: Why) {
        self.out.risk.get_or_insert(why);
    }

    fn never(&mut self, why: Why) {
        self.out.never.get_or_insert(why);
    }

    fn all(&mut self, command: &str) -> Fine {
        let (all, plain) = pieces(command, self.shell)?;
        let mut begun = false;
        for (i, p) in all.iter().enumerate() {
            self.piped = i > 0 && all[i - 1].join == Join::Pipe;
            let words = self.without_settings(&p.words)?;
            let first = &words[0];
            let name = first.text.to_lowercase();
            if !first.quoted && ["cd", "set-location", "sl", "chdir"].contains(&name.as_str()) {
                // Only at the beginning: after `||` or `&&` it may not happen, and then the rest runs in another folder.
                if begun || p.join == Join::Pipe || !p.into.is_empty() {
                    return Err(UNREAD);
                }
                self.enter(&words[1..])?;
                continue;
            }
            begun = true;
            if words.iter().any(|w| elsewhere(&w.text)) {
                return Err(PLACE);
            }
            for file in &p.into {
                self.output(file)?;
            }
            if !first.quoted && !first.glob {
                self.program(words)?;
            } else if self.shell != Shell::PowerShell || words.len() > 1 || !first.quoted {
                return Err(UNREAD);
            }
            // Otherwise it's a text that PowerShell gives to the next program.
        }
        if !plain {
            self.never(VARIES);
        }
        Ok(())
    }

    /// `CI=1 npm test`. Only settings that no program takes for a command.
    fn without_settings<'w>(&self, words: &'w [Word]) -> Result<&'w [Word], Why> {
        let mut words = words;
        if self.shell != Shell::Bash {
            return Ok(words);
        }
        const FINE: [&str; 6] = [
            "CI",
            "NODE_ENV",
            "FORCE_COLOR",
            "NO_COLOR",
            "RUST_BACKTRACE",
            "TZ",
        ];
        while let Some((name, _)) = words[0].text.split_once('=') {
            if !FINE.contains(&name) {
                return Err(ARGS);
            }
            words = words.get(1..).filter(|w| !w.is_empty()).ok_or(UNREAD)?;
        }
        // `timeout 60 npm test`
        let limit = |w: &Word| number(w.text.trim_end_matches(['s', 'm']));
        if words[0].text == "timeout" && words.len() > 2 && limit(&words[1]) {
            words = &words[2..];
        }
        Ok(words)
    }

    fn enter(&mut self, words: &[Word]) -> Fine {
        let named = |w: &Word| {
            ["-path", "-literalpath"].contains(&w.text.to_lowercase().as_str())
                && self.shell == Shell::PowerShell
        };
        let to = match words {
            [to] => to,
            [p, to] if named(p) => to,
            _ => return Err(UNREAD),
        };
        if to.glob || to.text.starts_with('-') {
            return Err(UNREAD);
        }
        let folder = self.path(&to.text)?;
        if !self.copy.join(&folder).is_dir() {
            return Err(UNREAD);
        }
        self.cwd = folder;
        Ok(())
    }

    /// Where this path is, from the top of the copy and without `.`. With a wildcard: the folder it looks in.
    fn path(&self, w: &str) -> Result<String, Why> {
        let mut w = w.replace('\\', "/");
        if w.contains("://") {
            return Err(SENDS);
        }
        // Where `..` ends depends on links, and on who follows them.
        if w.starts_with('~') || w.split('/').any(|p| p == "..") {
            return Err(OUTSIDE);
        }
        // A wildcard can find `.env` too.
        let finds =
            |n: &str| n.contains(['*', '?', '[']) && (n.starts_with('.') || n.ends_with("env"));
        if keys(&w) || w.to_lowercase().split('/').any(finds) {
            return Err(KEYS);
        }
        // How Git Bash writes `C:/`.
        let b = w.as_bytes();
        if cfg!(windows)
            && self.shell == Shell::Bash
            && b.len() > 2
            && (b[0], b[2]) == (b'/', b'/')
            && b[1].is_ascii_alphabetic()
        {
            w = format!("{}:{}", &w[1..2], &w[2..]);
        }
        if let Some(star) = w.find(['*', '?', '[']) {
            w.truncate(w[..star].rfind('/').map_or(0, |i| i + 1));
        }
        let whole = w.starts_with('/') || w.as_bytes().get(1) == Some(&b':');
        if !whole && !self.cwd.is_empty() {
            w = format!("{}/{w}", self.cwd);
        }
        let parts: Vec<&str> = w.split('/').filter(|p| *p != ".").collect();
        let mut clean = parts.join("/");
        if !whole {
            clean = clean.trim_matches('/').into();
        }
        match agents::place(self.copy, if clean.is_empty() { "." } else { &clean }) {
            Place::Inside => {}
            Place::Git => return Err(GIT),
            Place::Outside => return Err(OUTSIDE),
            Place::Unknown => return Err(PLACE),
        }
        if whole {
            let top = self.copy.to_string_lossy().replace('\\', "/");
            let same = clean
                .get(..top.len())
                .is_some_and(|c| c.eq_ignore_ascii_case(&top));
            if !same {
                return Err(PLACE);
            }
            clean = clean[top.len()..].trim_matches('/').into();
        }
        Ok(clean.trim_end_matches('/').into())
    }

    /// A word that can be a path, a name or a plain text.
    fn arg(&self, w: &Word) -> Fine {
        let free = w.quoted && w.text.contains(' ') && !w.text.contains(['/', '\\']);
        if free || w.text.is_empty() || w.text == "--" || w.text == "-" {
            return Ok(());
        }
        // `test/a.py::name` of pytest.
        self.path(w.text.split("::").next().unwrap_or_default())
            .map(drop)
    }

    /// Every word that isn't an option, and the value of each `--name=value`.
    fn args(&self, words: &[Word], ok: impl Fn(&str) -> bool) -> Fine {
        for w in words {
            if !is_option(w) {
                self.arg(w)?;
                continue;
            }
            let (name, value) = match w.text.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (w.text.as_str(), None),
            };
            // `-oC:/x` has a path right behind the letter.
            if !ok(name) || name.contains(['/', '\\', ':']) || name.contains("..") {
                return Err(ARGS);
            }
            if let Some(v) = value {
                self.arg(&Word {
                    text: v.into(),
                    ..w.clone()
                })?;
            }
        }
        Ok(())
    }

    /// A file or folder that this makes, changes, moves or deletes.
    fn changes(&mut self, w: &Word) -> Result<String, Why> {
        self.never(CHANGES);
        let to = self.path(&w.text)?;
        // With a wildcard `to` is only the folder.
        let name = w.text.replace('\\', "/");
        if runs_later(&to) || name.split('/').any(runs_later) && !name.contains(':') {
            return Err(LATER);
        }
        self.out.touches.insert(to.clone());
        Ok(to)
    }

    fn writes(&mut self, w: &Word) -> Fine {
        // PowerShell fills in wildcards itself, also between quotes, and they could find `.git`.
        if w.glob || self.shell == Shell::PowerShell && w.text.contains(['*', '?', '[']) {
            return Err(VARIES);
        }
        let to = self.changes(w)?;
        if unseen(&to) {
            self.risk(UNSEEN);
        }
        Ok(())
    }

    fn output(&mut self, w: &Word) -> Fine {
        if w.text == "/dev/null" && self.shell == Shell::Bash {
            return Ok(());
        }
        self.writes(w)
    }

    fn deletes(&mut self, w: &Word) -> Fine {
        let to = self.changes(w)?;
        let name = w.text.replace('\\', "/");
        let name = name.trim_end_matches('/').rsplit('/').next();
        let name = name.unwrap_or_default();
        let wild = name.contains(['*', '?', '[']);
        if to.is_empty() && (!wild || name.chars().all(|c| "*?.".contains(c))) {
            return Err(DELETES);
        }
        self.out.wide |= wild || w.glob || self.copy.join(&to).is_dir();
        Ok(())
    }

    fn here(&self, file: &str) -> String {
        if self.cwd.is_empty() {
            file.into()
        } else {
            format!("{}/{file}", self.cwd)
        }
    }

    /// Looks only whether the name is there.
    fn has(&self, file: &str) -> bool {
        self.copy.join(self.here(file)).symlink_metadata().is_ok()
    }

    fn text(&self, file: &str) -> Option<String> {
        files::read_text(self.copy, &self.here(file)).ok()
    }

    /// What is allowed from now on only holds as long as these stay as they are.
    fn seal(&mut self, files: &str) {
        for f in files.split(' ') {
            let here = self.here(f);
            self.out.seals.insert(here);
            self.out.seals.insert(f.into());
        }
    }

    /// The first word is a file with code in the copy.
    fn script(&mut self, words: &[Word]) -> Fine {
        let [file, rest @ ..] = words else {
            return Err(INLINE);
        };
        if file.text.starts_with('-') || file.glob {
            return Err(INLINE);
        }
        let file = self.path(&file.text)?;
        if !self.copy.join(&file).is_file() {
            // Made by the same command, or not there. Then nobody knows yet what is in it.
            self.never(VARIES);
        }
        self.out.seals.insert(file);
        self.out.code = true;
        self.args(rest, |_| true)
    }

    fn program(&mut self, words: &[Word]) -> Fine {
        let (first, args) = (words[0].text.as_str(), &words[1..]);
        if first.contains(['/', '\\']) {
            let file = self.path(first)?;
            if !self.copy.join(&file).is_file() {
                return Err(UNKNOWN);
            }
            self.never(IN_COPY);
            self.out.code = true;
            return self.args(args, |_| true);
        }
        if self.shell == Shell::PowerShell
            && let Some(known) = self.cmdlet(&first.to_lowercase(), args)
        {
            return known;
        }
        let name = first.strip_suffix(".exe").or(first.strip_suffix(".cmd"));
        let name = name.unwrap_or(first);
        if PROGRAM_ENDS
            .iter()
            .any(|e| self.has(&format!("{name}.{e}")))
        {
            return Err(SHADOW);
        }
        let sub = args.first().map_or("", |w| w.text.as_str());
        let rest = args.get(1..).unwrap_or_default();
        const TELLS: &str = " node npm pnpm yarn bun deno python python3 py pip cargo rustc git gh docker java dotnet uv ruff \
            ollama make ";
        if args.len() == 1
            && ["--version", "-V", "-v"].contains(&sub)
            && TELLS.contains(&format!(" {name} "))
        {
            return Ok(());
        }
        match name {
            // ---------- looks, and changes nothing
            "echo" | "printf" | "true" | "false" | "pwd" | "sleep" | "whoami" => Ok(()),
            "which" | "where" | "type" => self.args(args, |_| false),
            "date" if args.iter().all(|a| a.text.starts_with('+')) => Ok(()),
            "ls" => self.args(args, |o| short(o, "aAlhRtSrdFGp") || o == "--color"),
            "dir" | "tree" => self.args(args, |o| short(o, "aLd")),
            "cat" => self.args(args, |o| short(o, "nAbEsTv")),
            "head" | "tail" => self.args(args, |o| short(o, "ncq")),
            "wc" => self.args(args, |o| short(o, "lwcmL")),
            "stat" | "file" | "basename" | "dirname" | "realpath" | "cmp" => {
                self.args(args, |o| short(o, "bs"))
            }
            "du" | "df" => self.args(args, |o| short(o, "shackd") || o == "--max-depth"),
            "diff" => self.args(args, |o| short(o, "urNqwBbi") || o == "--brief"),
            "tr" => Ok(()),
            "cut" => self.args(args, |o| o.starts_with('-') && !o.starts_with("--")),
            "uniq" if args.iter().filter(|a| !is_option(a)).count() < 2 => {
                self.args(args, |o| short(o, "cdui"))
            }
            "sort" => self.args(args, |o| short(o, "rnuhVfbk")),
            "grep" | "egrep" | "fgrep" | "rg" => self.search(name, args),
            "find" => {
                const TESTS: &str = " -name -iname -type -maxdepth -mindepth -not -path -o -print -size -newer -mtime -mmin \
                    -empty -prune -a ";
                let from = args.iter().take_while(|a| !is_option(a)).count();
                const VALUES: &str =
                    " -name -iname -type -maxdepth -mindepth -path -size -mtime -mmin ";
                let mut tests = args[from..].iter();
                while let Some(t) = tests.next() {
                    if t.text == "-newer" {
                        self.path(&tests.next().ok_or(ARGS)?.text)?;
                    } else if VALUES.contains(&format!(" {} ", t.text)) {
                        // Only compared with a name or a number.
                        tests.next();
                    } else if t.text != "!" && !TESTS.contains(&format!(" {} ", t.text)) {
                        return Err(ARGS);
                    }
                }
                self.args(&args[..from], |_| false)
            }
            "sed" => {
                // `sed -n '1,20p' file`: these lines of it.
                let lines = |t: &str| {
                    t.strip_suffix('p').is_some_and(|t| {
                        !t.is_empty()
                            && t.chars()
                                .all(|c| c.is_ascii_digit() || c == ',' || c == '$')
                    })
                };
                match args {
                    [n, what, files @ ..] if n.text == "-n" && lines(&what.text) => {
                        self.args(files, |_| false)
                    }
                    _ => Err(INLINE),
                }
            }

            // ---------- files of the copy
            "mkdir" | "touch" | "cp" | "mv" => {
                let letters = if name == "cp" { "rRafvnp" } else { "pfvn" };
                for a in args {
                    if is_option(a) {
                        if !short(&a.text, letters) {
                            return Err(ARGS);
                        }
                    } else if name == "cp" && a.text.ends_with("/.") {
                        // Also what is hidden in that folder, such as `.git`.
                        return Err(VARIES);
                    } else {
                        self.writes(a)?;
                    }
                }
                Ok(())
            }
            "rm" | "rmdir" => {
                for a in args {
                    if !is_option(a) {
                        self.deletes(a)?;
                    } else if !short(&a.text, "rRfvd") {
                        return Err(ARGS);
                    }
                }
                Ok(())
            }

            // ---------- the project's own code
            "npm" | "pnpm" | "yarn" | "bun" => self.package(name, args),
            "npx" | "bunx" => self.tool(args),
            "node" => {
                const KNOWN: &str = " --test --check -c --watch --experimental-strip-types --test-reporter --no-warnings \
                    --test-only ";
                let options = args.iter().take_while(|a| is_option(a)).count();
                let (options, files) = args.split_at(options);
                let known = |o: &Word| {
                    KNOWN.contains(&format!(" {} ", o.text.split('=').next().unwrap_or("")))
                };
                if !options.iter().all(known) {
                    return Err(INLINE);
                }
                self.seal("package.json");
                let test = options.iter().any(|o| o.text == "--test");
                if test && files.is_empty() || files.iter().any(|f| f.glob) {
                    self.out.code = true;
                    return self.args(files, |_| false);
                }
                self.script(files)
            }
            "bash" | "sh" => {
                self.script(args)?;
                if let Some(why) = self.text(&args[0].text).as_deref().and_then(sends) {
                    return Err(why);
                }
                Ok(())
            }
            "python" | "python3" | "py" => {
                if sub != "-m" {
                    return self.script(args);
                }
                let module = rest.first().map_or("", |w| w.text.as_str());
                const KNOWN: &str =
                    " pytest unittest mypy ruff black isort flake8 py_compile compileall ";
                if module == "pip" {
                    return Err(INSTALL);
                }
                if module.is_empty() || !KNOWN.contains(&format!(" {module} ")) {
                    return Err(INLINE);
                }
                // Python looks for the module in this folder first.
                if self.has(&format!("{module}.py")) || self.has(module) {
                    return Err(SHADOW);
                }
                self.python(&rest[1..])
            }
            "pytest" | "ruff" | "mypy" | "black" | "isort" | "flake8" | "pyright" => {
                self.python(args)
            }
            "cargo" => {
                const KNOWN: &str =
                    " test t check c build b clippy fmt run r bench doc tree metadata nextest ";
                match sub {
                    "publish" | "yank" | "login" | "owner" => return Err(PUBLISH),
                    "install" | "add" | "update" | "binstall" => return Err(INSTALL),
                    s if s.is_empty() || !KNOWN.contains(&format!(" {s} ")) => return Err(UNKNOWN),
                    _ => {}
                }
                // Settings on the command line can name a program, such as `--config target.x.runner=…`.
                let bad = |t: &str| {
                    t.starts_with("-Z")
                        || t.starts_with("-C")
                        || means(t, &["--config", "--manifest-path"])
                };
                if rest.iter().any(|a| bad(&a.text)) {
                    return Err(ARGS);
                }
                self.seal("Cargo.toml .cargo/config.toml .cargo/config build.rs rust-toolchain.toml rust-toolchain");
                self.out.code = true;
                self.args(rest, |_| true)
            }
            "go" => {
                const BAD: &str = " exec toolexec overlay modfile C ldflags gccgoflags gcflags asmflags compiler vettool pkgdir ";
                match sub {
                    "get" | "install" | "mod" => return Err(INSTALL),
                    "doc" | "list" | "version" | "test" | "build" | "vet" | "run" | "fmt" => {}
                    _ => return Err(UNKNOWN),
                }
                let name = |a: &Word| {
                    let name = a.text.trim_start_matches('-');
                    name.split('=').next().unwrap_or_default().to_string()
                };
                if rest
                    .iter()
                    .any(|a| is_option(a) && BAD.contains(&format!(" {} ", name(a))))
                {
                    return Err(ARGS);
                }
                // `go run example.com/x@latest` gets it first.
                if rest.iter().any(|a| a.text.contains('@')) {
                    return Err(INSTALL);
                }
                self.seal("go.mod go.work");
                self.out.code = true;
                let mut words = rest.to_vec();
                // `./...` is every folder below.
                words
                    .iter_mut()
                    .for_each(|w| w.text = w.text.replace("/...", ""));
                self.args(&words, |_| true)
            }
            "deno" => {
                self.seal("deno.json deno.jsonc");
                match sub {
                    "test" | "check" | "lint" | "fmt" => {
                        self.out.code = true;
                        self.args(rest, |o| !means(o, &["--config", "--import-map"]))
                    }
                    "run" => {
                        let rights = |a: &&Word| a.text.starts_with("--allow") || a.text == "-A";
                        self.script(&rest[rest.iter().take_while(rights).count()..])
                    }
                    _ => Err(UNKNOWN),
                }
            }
            "dotnet" | "mvn" | "gradle" | "make" => {
                if let Some(why) = args.iter().find_map(|a| sends(&a.text)) {
                    return Err(why);
                }
                if name == "make" {
                    let odd =
                        |a: &Word| a.text.contains('=') || is_option(a) && !short(&a.text, "jksB");
                    if args.iter().any(odd) {
                        return Err(ARGS);
                    }
                    let rules = self.text("Makefile").or_else(|| self.text("makefile"));
                    if let Some(why) = sends(&rules.ok_or(UNKNOWN)?) {
                        return Err(why);
                    }
                } else if !" build test format run compile package verify check "
                    .contains(&format!(" {sub} "))
                    || sub.is_empty()
                {
                    return Err(UNKNOWN);
                }
                // Their files can name other files, so Savrion can't tell when they change.
                self.never(VARIES);
                self.out.code = true;
                self.args(args, |_| true)
            }

            // ---------- Git, and what is outside
            "git" => self.git(args),
            "gh" => {
                let two = rest.first().map_or("", |w| w.text.as_str());
                let looks = matches!(
                    (sub, two),
                    ("pr", "checks" | "list" | "view" | "status" | "diff")
                        | ("run", "list" | "view")
                        | ("issue", "list" | "view" | "status")
                );
                if !looks {
                    return Err(SENDS);
                }
                const KNOWN: &str = " --log-failed --log --limit --json --state --comments ";
                let fine = |a: &Word| match is_option(a) {
                    true => KNOWN.contains(&format!(" {} ", a.text)),
                    false => a
                        .text
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == ','),
                };
                if !rest[1..].iter().all(fine) {
                    return Err(ARGS);
                }
                self.risk(LOGIN);
                Ok(())
            }
            "docker" => {
                let compose = sub == "compose"
                    && rest
                        .first()
                        .is_some_and(|w| w.text == "logs" || w.text == "ps");
                if !compose && !["ps", "images"].contains(&sub) {
                    return Err(OTHERS);
                }
                if compose {
                    self.seal("compose.yaml compose.yml docker-compose.yml docker-compose.yaml");
                }
                let known = ["-a", "--all", "--tail", "--no-color"];
                if args
                    .iter()
                    .any(|a| is_option(a) && !known.contains(&a.text.as_str()))
                {
                    return Err(ARGS);
                }
                Ok(())
            }
            "ollama" if args.len() == 1 && ["list", "ps"].contains(&sub) => Ok(()),
            "curl" => {
                // Only looking at a server on this computer, such as the project's own.
                let near = |u: &str| {
                    let rest = ["http://localhost:", "http://127.0.0.1:"]
                        .iter()
                        .find_map(|h| u.strip_prefix(h));
                    rest.is_some_and(|r| number(r.split('/').next().unwrap_or_default()))
                };
                let (options, urls): (Vec<&Word>, Vec<&Word>) =
                    args.iter().partition(|a| is_option(a));
                let fine = options.iter().all(|o| short(&o.text, "sSfiI"));
                match urls.as_slice() {
                    [u] if fine && near(&u.text) => Ok(()),
                    _ => Err(SENDS),
                }
            }
            _ => Err(outside(&name.to_lowercase())),
        }
    }

    fn search(&mut self, name: &str, args: &[Word]) -> Fine {
        // Not: following links, patterns from a file, or a program that rg starts for each file.
        const KNOWN: &str = " --include --exclude --exclude-dir --color --line-number --ignore-case --recursive --count \
            --files-with-matches --fixed-strings --extended-regexp --word-regexp --context --files --hidden --glob --type \
            --no-heading --max-count --only-matching --no-messages ";
        let letters = match name {
            "rg" => "nilcSFwUABCmoNgthsv",
            _ => "nilcrEFwABCmohHsvqPx",
        };
        // The pattern is the first word without a name. The word after `-A` can be that too; then the pattern counts as a
        // path, which is stricter.
        // With `--files` there is none: all of them are places.
        let pattern = args.iter().position(|a| !is_option(a));
        let pattern = pattern.filter(|_| args.iter().all(|a| a.text != "--files"));
        for (i, a) in args.iter().enumerate() {
            let value = i > 0 && ["-g", "--glob"].contains(&args[i - 1].text.as_str());
            if Some(i) == pattern || value && !a.text.contains("..") {
                continue;
            }
            let a = Word {
                text: a.text.replace('*', ""),
                ..a.clone()
            };
            self.args(&[a], |o| {
                short(o, letters) || KNOWN.contains(&format!(" {o} "))
            })?;
        }
        Ok(())
    }

    fn python(&mut self, args: &[Word]) -> Fine {
        self.seal(
            "pyproject.toml pytest.ini setup.cfg tox.ini conftest.py mypy.ini ruff.toml .flake8",
        );
        self.out.code = true;
        self.args(args, |o| o != "-p" && o != "-c")
    }

    fn package(&mut self, name: &str, args: &[Word]) -> Fine {
        let Some(sub) = args.first().map(|w| w.text.as_str()) else {
            return if name == "yarn" {
                self.install(args)
            } else {
                Err(UNKNOWN)
            };
        };
        let after = &args[1..];
        let (script, rest) = match sub {
            "ci" if name != "bun" => return self.install(after),
            "install" | "i" if after.iter().all(is_option) => return self.install(after),
            "install" | "i" | "add" | "update" | "up" | "upgrade" | "create" | "init" | "dlx"
            | "x" => return Err(INSTALL),
            "publish" | "version" | "login" | "token" | "owner" | "deprecate" | "dist-tag"
            | "unpublish" => return Err(PUBLISH),
            "exec" if name != "npm" => return self.tool(after),
            "exec" | "config" | "set" | "link" | "unlink" | "explore" => return Err(ARGS),
            "ls" | "list" | "why" | "outdated" | "explain" => {
                return self.args(after, |o| o == "--depth" || o == "--all");
            }
            "run" | "run-script" => (args.get(1).ok_or(UNKNOWN)?.text.as_str(), &args[2..]),
            "t" | "tst" if name == "npm" => ("test", after),
            // Bun has a test runner of its own.
            "test" if name == "bun" => {
                self.seal("package.json bunfig.toml");
                self.out.code = true;
                return self.args(after, |o| !means(o, &["--preload", "--config"]));
            }
            "test" | "start" => (sub, after),
            s if name == "npm" || s.starts_with('-') => return Err(ARGS),
            s => (s, after),
        };
        let json = self.text("package.json").ok_or(NO_SCRIPT)?;
        let json: serde_json::Value = serde_json::from_str(&json).map_err(|_| NO_SCRIPT)?;
        let scripts: BTreeMap<&str, &str> = json["scripts"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.as_str(), v.as_str()?)))
            .collect();
        let find = |n: &str| scripts.get_key_value(n).map(|(k, _)| *k);
        find(script).ok_or(NO_SCRIPT)?;
        // With the ones before and after it, which npm runs too, and the ones that those start.
        let around = [
            format!("pre{script}"),
            script.into(),
            format!("post{script}"),
        ];
        let mut todo: Vec<&str> = around.iter().filter_map(|n| find(n)).collect();
        let shown: Vec<&str> = todo.iter().map(|n| scripts[n]).collect();
        self.out.runs = Some(shown.join(" && "));
        let mut seen = BTreeSet::new();
        while let Some(n) = todo.pop() {
            if !seen.insert(n) {
                continue;
            }
            let text = scripts[n];
            if let Some(why) = sends(text).or_else(|| sends(n)) {
                return Err(why);
            }
            let words: Vec<&str> = text
                .split(|c: char| c.is_whitespace() || "\"'&|;".contains(c))
                .filter(|w| !w.is_empty())
                .collect();
            const RUNNERS: [&str; 8] = [
                "npm",
                "pnpm",
                "yarn",
                "bun",
                "run-s",
                "run-p",
                "npm-run-all",
                "concurrently",
            ];
            if words
                .iter()
                .any(|w| RUNNERS.iter().any(|r| w.starts_with(r)))
            {
                let named = |k: &str| {
                    words.iter().any(|w| {
                        let w = w.trim_start_matches("npm:");
                        w == k || w.strip_suffix('*').is_some_and(|p| k.starts_with(p))
                    })
                };
                todo.extend(scripts.keys().filter(|k| named(k)));
            }
            const OTHERS: &str = " turbo nx lerna cd -r --recursive --filter -w --workspace --workspaces -ws --prefix workspaces \
                workspace ";
            if words
                .iter()
                .any(|w| OTHERS.contains(&format!(" {} ", w.split('=').next().unwrap_or_default())))
            {
                self.never(PACKAGES);
            }
            // npm starts scripts with cmd, and that looks for programs in the folder first.
            let name = |w: &&&str| {
                w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
            };
            for w in words.iter().filter(name) {
                for e in PROGRAM_ENDS {
                    let file = self.here(&format!("{w}.{e}"));
                    self.out.seals.insert(file);
                }
            }
        }
        self.seal("package.json .npmrc pnpm-workspace.yaml .yarnrc.yml .yarnrc bunfig.toml");
        self.out.code = true;
        // npm takes these for itself, in PowerShell also after `--`.
        const OWN: [&str; 14] = [
            "--script-shell",
            "--prefix",
            "--userconfig",
            "--globalconfig",
            "--node-options",
            "--shell",
            "--registry",
            "--workspace",
            "--workspaces",
            "--cache",
            "--cwd",
            "--dir",
            "--filter",
            "--use-yarnrc",
        ];
        if for_cmd(rest) {
            return Err(UNREAD);
        }
        if rest
            .iter()
            .any(|a| means(&a.text, &OWN) || ["-w", "-C"].contains(&a.text.as_str()))
        {
            return Err(ARGS);
        }
        self.args(rest, |_| true)
    }

    /// Only what the project already asks for.
    fn install(&mut self, options: &[Word]) -> Fine {
        const KNOWN: &str = " --no-audit --no-fund --silent --legacy-peer-deps --ignore-scripts --frozen-lockfile \
            --prefer-offline --no-progress --immutable ";
        if options
            .iter()
            .any(|o| !KNOWN.contains(&format!(" {} ", o.text)))
        {
            return Err(ARGS);
        }
        self.text("package.json").ok_or(NO_SCRIPT)?;
        self.seal(
            "package.json .npmrc package-lock.json pnpm-lock.yaml pnpm-workspace.yaml yarn.lock bun.lock bun.lockb \
             .yarnrc.yml .yarnrc .pnpmfile.cjs bunfig.toml",
        );
        self.out.code = true;
        Ok(())
    }

    /// `npx tsc`: only a tool that the project has. Any other is downloaded and run.
    fn tool(&mut self, args: &[Word]) -> Fine {
        let args = match args.first() {
            Some(a) if a.text == "--no-install" || a.text == "--no" => &args[1..],
            _ => args,
        };
        let tool = args.first().map_or("", |w| w.text.as_str());
        let plain = tool
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
        if tool.is_empty() || !plain || tool.starts_with('-') {
            return Err(INSTALL);
        }
        if let Some(why) = args.iter().find_map(|a| sends(&a.text)) {
            return Err(why);
        }
        let bin = format!("node_modules/.bin/{tool}");
        if !self.has(&bin) && !self.has(&format!("{bin}.cmd")) {
            return Err(INSTALL);
        }
        if for_cmd(args) {
            return Err(UNREAD);
        }
        self.seal(&format!(
            "{bin} {bin}.cmd {bin}.ps1 {tool}.exe {tool}.cmd {tool}.bat package.json .npmrc"
        ));
        self.out.code = true;
        self.args(&args[1..], |_| true)
    }

    fn git(&mut self, args: &[Word]) -> Fine {
        let args = match args.first() {
            Some(a) if a.text == "--no-pager" => &args[1..],
            _ => args,
        };
        let sub = args.first().map_or("", |w| w.text.as_str());
        let rest = args.get(1..).unwrap_or_default();
        match sub {
            "status" | "diff" | "log" | "show" | "blame" | "shortlog" | "describe"
            | "merge-base" | "rev-parse" | "ls-files" | "grep" | "ls-tree" => {}
            "add" | "commit" | "restore" | "checkout" | "switch" | "mv" | "rm" | "reset"
            | "revert" => {
                self.out.git = true;
                self.never(CLEANS)
            }
            "branch" | "tag" | "stash" => {
                const LISTS: &str = " -a -v -l --list list --show-current ";
                if rest.is_empty() && sub == "stash"
                    || rest
                        .iter()
                        .any(|a| !LISTS.contains(&format!(" {} ", a.text)))
                {
                    self.out.git = true;
                    self.never(CLEANS);
                }
            }
            "remote" if rest.iter().all(|a| a.text == "-v") => {}
            "push" | "send-pack" | "send-email" | "request-pull" => return Err(PUSH),
            "fetch" | "pull" | "clone" | "submodule" | "lfs" | "ls-remote" => return Err(SENDS),
            "config" | "remote" => return Err(GIT),
            s if s.starts_with('-') => return Err(GIT),
            "clean" | "rebase" | "filter-branch" | "bisect" | "worktree" | "gc" | "prune"
            | "reflog" | "update-ref" | "update-index" | "merge" | "cherry-pick" | "am"
            | "apply" | "hook" => return Err(CLEANS),
            // Another name can be an alias, and that can be any program.
            _ => return Err(UNKNOWN),
        }
        // A setting that the copy takes from another file can change without this one.
        match computer::read_plain_text(&self.copy.join(".git/config")) {
            Ok(c) if !c.to_lowercase().contains("include") => {
                self.out.seals.insert(".git/config".into());
            }
            _ => self.never(GIT),
        }
        // Options that write a file, start a program or look somewhere else.
        const BAD: [&str; 20] = [
            "--output",
            "--ext-diff",
            "--textconv",
            "--no-index",
            "--open-files-in-pager",
            "--exec",
            "--git-dir",
            "--work-tree",
            "--contents",
            "--template",
            "--pathspec-from-file",
            "--strategy",
            "--gpg-sign",
            "--filters",
            "--edit",
            "--file",
            "--ignore-revs-file",
            "--exclude-from",
            "--exclude-per-directory",
            "--local-user",
        ];
        // A word that is only a text: a message, or what `log` and `grep` look for.
        let mut message = false;
        let mut pattern = sub == "grep";
        for a in rest {
            if std::mem::take(&mut message) {
                continue;
            }
            let t = a.text.as_str();
            if is_option(a) {
                let bad = means(t, &BAD)
                    || names_file(sub, t)
                    || ["-s", "-u"].contains(&t) && sub == "tag";
                if bad {
                    return Err(ARGS);
                }
                let one = !t.starts_with("--");
                message = ["--message", "--author", "--grep"].contains(&t)
                    || ["-S", "-G"].contains(&t) && sub != "commit"
                    || one && t.ends_with('m') && ["commit", "tag", "stash"].contains(&sub);
                continue;
            }
            if std::mem::take(&mut pattern) {
                continue;
            }
            // `HEAD:src/a.js`
            let file = match t.split_once(':') {
                Some((rev, file)) if rev.len() > 1 => file,
                _ => t,
            };
            self.arg(&Word {
                text: file.into(),
                ..a.clone()
            })?;
            match sub {
                "mv" => self.writes(a)?,
                "rm" => self.deletes(a)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// PowerShell's own commands, also under their short names. None: it isn't one of these.
    fn cmdlet(&mut self, name: &str, args: &[Word]) -> Option<Fine> {
        // What the words without a name are, and the last one counts for all that follow: p a path, w a path it writes,
        // d one it deletes, t a text.
        let kinds = match name {
            "get-childitem" | "gci" | "ls" | "dir" => "pt",
            "get-content" | "gc" | "cat" | "type" | "get-item" | "gi" | "test-path"
            | "resolve-path" | "get-filehash" => "p",
            "select-string" | "sls" => "tp",
            "write-output" | "write-host" | "echo" | "write" | "select-object" | "select"
            | "measure-object" | "measure" | "sort-object" | "sort" | "get-location" | "gl"
            | "pwd" | "out-null" | "out-string" | "format-table" | "ft" | "format-list" | "fl"
            | "get-date" | "get-command" | "gcm" | "start-sleep" | "sleep" => "t",
            "set-content" | "add-content" | "ac" | "out-file" => "wt",
            "new-item" | "ni" | "mkdir" | "md" | "copy-item" | "cp" | "copy" | "cpi"
            | "move-item" | "mv" | "move" | "mi" => "w",
            "remove-item" | "rm" | "del" | "erase" | "rd" | "ri" | "rmdir" => "d",
            _ => return None,
        };
        Some(self.cmdlet_words(name, kinds.as_bytes(), args))
    }

    fn cmdlet_words(&mut self, name: &str, kinds: &[u8], args: &[Word]) -> Fine {
        const ALONE: &str = " -force -recurse -nonewline -append -raw -file -directory -name -hidden -simplematch \
            -casesensitive -quiet -list -allmatches -noclobber -unique -descending -line -word -character -autosize -wrap \
            -passthru ";
        const TEXTS: &str = " -value -filter -include -exclude -pattern -property -expandproperty -encoding -erroraction -ea \
            -totalcount -tail -head -first -last -skip -depth -context -width -index -foregroundcolor -seconds -milliseconds \
            -algorithm -format -pathtype -inputobject ";
        const PATHS: [&str; 4] = ["-path", "-literalpath", "-filepath", "-destination"];
        let new = matches!(name, "new-item" | "ni");
        let path = kinds[0].clamp(b'd', b'w');
        let path = if path == b't' { b'p' } else { path };
        let (mut n, mut last) = (0, b't');
        // `ls | Remove-Item` deletes everything that `ls` finds, and `'C:\x' | ls` gives that file to the next one. Only a
        // command whose other words are texts (`sls`, `Set-Content`) can take the text itself.
        if self.piped && matches!(kinds, b"p" | b"pt" | b"w" | b"d") {
            return Err(VARIES);
        }
        let mut args = args.iter();
        while let Some(a) = args.next() {
            // The next part of a list is the same thing as the part before it.
            if a.listed {
                self.one(last, a)?;
                continue;
            }
            if !a.text.starts_with('-') || a.quoted {
                last = kinds[n.min(kinds.len() - 1)];
                n += 1;
                self.one(last, a)?;
                continue;
            }
            let option = a.text.to_lowercase();
            let is = |list: &str| list.contains(&format!(" {option} "));
            let named = new && option == "-name";
            if is(ALONE) && !named {
                continue;
            }
            // Short for -Recurse and -Force. With deleting these can't be anything else. PowerShell doesn't know `-rf`:
            // then it deletes nothing.
            if kinds == b"d" && ["-r", "-fo", "-rf", "-fr"].contains(&option.as_str()) {
                continue;
            }
            let value = args.next().filter(|v| !v.listed).ok_or(UNREAD)?;
            if new && ["-itemtype", "-type"].contains(&option.as_str()) {
                // A link could lead out of the copy.
                if !["file", "directory"].contains(&value.text.to_lowercase().as_str()) {
                    return Err(ARGS);
                }
                continue;
            }
            last = match option.as_str() {
                o if PATHS.contains(&o) || named => path,
                _ if is(TEXTS) => b't',
                _ => return Err(ARGS),
            };
            self.one(last, value)?;
            // What has a name isn't expected without one anymore.
            if last == path && kinds[0] != b't' || option == "-pattern" {
                n = n.max(1);
            }
        }
        Ok(())
    }

    fn one(&mut self, kind: u8, w: &Word) -> Fine {
        match kind {
            b'p' => self.path(&w.text).map(drop),
            b'w' => self.writes(w),
            b'd' => self.deletes(w),
            _ => Ok(()),
        }
    }
}

/// Why a program that isn't read always asks.
fn outside(name: &str) -> Why {
    const REACH: &str = " wget ssh scp sftp rsync ftp nc telnet invoke-webrequest iwr invoke-restmethod irm vercel netlify wrangler \
        firebase heroku fly flyctl aws gcloud az kubectl helm terraform stripe ";
    const DATA: &str = " psql mysql sqlite3 redis-cli mongosh mongo prisma sqlcmd supabase ";
    const GETS: &str =
        " pip pip3 uv poetry gem bundle composer brew winget choco scoop apt apt-get corepack ";
    const RUNS: &str = " kill taskkill stop-process start start-process shutdown schtasks reg sc net netsh sudo runas podman ";
    const CODE: &str = " powershell pwsh cmd zsh wsl eval source . iex invoke-expression xargs env exec awk perl ruby php tee jq ";
    let is = |list: &str| list.contains(&format!(" {name} "));
    if is(REACH) {
        SENDS
    } else if is(DATA) {
        DATABASE
    } else if is(GETS) {
        INSTALL
    } else if is(RUNS) {
        OTHERS
    } else if is(CODE) {
        INLINE
    } else {
        UNKNOWN
    }
}

#[cfg(test)]
mod tests;
