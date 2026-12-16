//! What a text would add: an address, a command, the line that a page tells you to type (`claude mcp add ...`), or a piece of
//! settings. Only reads the text. Nothing is asked of the internet and nothing runs.
//!
//! A value of a variable or a header is never kept, only its name. The user puts the value in the environment.

use super::read::{clean, is_here, looks_secret, only_one};
use crate::problem;
use agents::{Runs, Server, line};
use protocol::{AgentKind, PlugCommand, PlugName, PlugPlan, Problem};
use serde_json::Value;

type Is<T> = Result<T, Problem>;

fn no<T>(text: &str) -> Is<T> {
    Err(problem(text, None))
}

const WHAT: &str =
    "Paste the address of a server, the command that starts it, or the line from its page.";
const SECRET: &str = "There is a key or a password in this. Savrion doesn’t keep those. Put it in an environment variable of your computer, and write it here as \
    -e NAME before the command.";

/// The server, and what the user should know about the text.
pub fn parse(text: &str, name: Option<&str>) -> Is<(Server, Vec<String>)> {
    if text.len() > 20_000 {
        return no("This is too long. Paste only the address or the command.");
    }
    let text = text
        .trim()
        .trim_start_matches("$ ")
        .trim_start_matches("> ")
        .trim();
    let mut notes = vec![];
    let mut server = if text.starts_with(['{', '"']) && text.contains(':') && text.contains('{') {
        from_settings(text, &mut notes)?
    } else if text.starts_with("http://") || text.starts_with("https://") {
        from_link(text)?
    } else {
        from_line(text, &mut notes)?
    };
    check(&server)?;
    if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
        server.name = name.into();
    }
    let fine = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if super::read::is_ours(&server.name) {
        return no("Savrion uses this name for its own tools. Give it another one.");
    }
    if server.name.is_empty() || server.name.len() > 60 || !server.name.chars().all(fine) {
        return no("A name has letters, digits, - and _, and no spaces.");
    }
    Ok((server, notes))
}

fn check(s: &Server) -> Is<()> {
    match &s.runs {
        Runs::Address { url } => {
            let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            if host.is_empty()
                || url.chars().any(|c| c.is_whitespace() || c.is_control())
                || !matches!(scheme, "http" | "https")
            {
                return no("This isn’t the address of a server.");
            }
            if host.contains('@')
                || rest.split(['/', '?', '&', '=', '#']).any(looks_secret)
                || names_secret(rest.split_once('?').map_or("", |q| q.1))
            {
                return no(
                    "There is a key in this address. Savrion doesn’t keep those. Look on its page for an address without one, with a sign-in or a header.",
                );
            }
            if scheme == "http" && !is_here(host) {
                return no(
                    "This address isn’t encrypted, so others could read along. Use one that begins with https.",
                );
            }
        }
        Runs::Program { command, args } => {
            if command.is_empty()
                || command.contains("://")
                || std::iter::once(command)
                    .chain(args)
                    .any(|a| a.chars().any(char::is_control))
            {
                return no(WHAT);
            }
            let secret = |(i, a): (usize, &String)| {
                let (name, value) = a.split_once('=').unwrap_or((a, ""));
                let after = args.get(i + 1).is_some_and(|n| !n.starts_with('-'));
                looks_secret(a)
                    || looks_secret(value)
                    || name.starts_with('-') && names_secret(name) && (!value.is_empty() || after)
            };
            if args.iter().enumerate().any(secret) {
                return no(SECRET);
            }
            // Claude would put a value there and Codex wouldn't, so it isn't clear what runs.
            if args.iter().any(|a| a.contains("${")) {
                return no(
                    "There is a ${NAME} in this command, and not every agent fills that in. Write the command without it.",
                );
            }
            // It decides what the next program does, so nobody can tell what runs.
            if command.contains(['|', '&', ';', '>', '<'])
                || args
                    .iter()
                    .any(|a| matches!(a.as_str(), "|" | "&&" | "||" | "&" | ";" | ">" | ">>" | "<"))
            {
                return no(
                    "This is more than one command. Paste only the one that starts the server.",
                );
            }
        }
    }
    let odd = |n: &String| {
        n.is_empty() || n.len() > 100 || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let vars = s.names.iter().chain(s.headers.iter().map(|h| &h.1));
    let header = |h: &(String, String)| {
        h.0.is_empty()
            || !h
                .0
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    match vars.into_iter().any(odd) || s.headers.iter().any(header) {
        true => no("One of the names in this isn’t a name that a computer takes."),
        false => Ok(()),
    }
}

pub(super) fn names_secret(text: &str) -> bool {
    let low = text.to_lowercase();
    ["key", "token", "secret", "passw", "auth"]
        .iter()
        .any(|w| low.contains(w))
}

fn from_link(url: &str) -> Is<Server> {
    let rest = url.split_once("://").map_or(url, |u| u.1);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.trim_start_matches("www.").to_lowercase();
    if host == "npmjs.com" {
        let package = path.strip_prefix("package/").unwrap_or_default();
        let package = package
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .trim_end_matches('/');
        // `name/v/1.2.3` is one version.
        let package = package
            .split_once("/v/")
            .map_or(package.to_string(), |(n, v)| format!("{n}@{v}"));
        if package.is_empty() {
            return no(WHAT);
        }
        let args = vec!["-y".into(), package];
        return Ok(of_program("npx".into(), args));
    }
    if ["github.com", "gitlab.com", "pypi.org", "bitbucket.org"].contains(&host.as_str()) {
        return no(
            "This is a page about it, and not the server itself. Copy the command or the address that this page gives for Claude Code or Codex, and paste that.",
        );
    }
    let name = plain_name(host.split(':').next().unwrap_or_default());
    Ok(Server {
        name,
        runs: Runs::Address { url: url.into() },
        names: vec![],
        headers: vec![],
    })
}

/// `mcp.sentry.dev` is sentry, and `@playwright/mcp@latest` playwright.
fn plain_name(of: &str) -> String {
    let skip = [
        "mcp",
        "server",
        "api",
        "www",
        "app",
        "latest",
        "com",
        "dev",
        "org",
        "net",
        "io",
        "ai",
        "co",
        "modelcontextprotocol",
        "exe",
        "js",
        "py",
        "mjs",
    ];
    let words = of.to_lowercase();
    let words: Vec<&str> = words
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let good: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !skip.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .collect();
    let name = if good.is_empty() { words } else { good }.join("-");
    name.chars()
        .take(40)
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

fn of_program(command: String, args: Vec<String>) -> Server {
    let package = package(&command, &args).map(|(_, p)| p);
    let script = || {
        args.iter()
            .find(|a| !a.starts_with('-'))
            .map(|a| a.rsplit(['/', '\\']).next().unwrap_or(a).to_string())
    };
    let file = || {
        command
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&command)
            .to_string()
    };
    let starts = ["node", "python", "python3", "cmd", "deno", "uv"]
        .contains(&file().to_lowercase().trim_end_matches(".exe"));
    let of = package
        .or_else(|| starts.then(script).flatten())
        .unwrap_or_else(file);
    Server {
        name: plain_name(&without_version(&of)),
        runs: Runs::Program { command, args },
        names: vec![],
        headers: vec![],
    }
}

fn without_version(package: &str) -> String {
    match package.char_indices().skip(1).find(|(_, c)| *c == '@') {
        Some((at, _)) => package[..at].into(),
        None => package.into(),
    }
}

/// Where a starter gets its program from, and which one.
fn package(command: &str, args: &[String]) -> Option<(&'static str, String)> {
    let file = command.rsplit(['/', '\\']).next()?.to_lowercase();
    let file = file.trim_end_matches(".cmd").trim_end_matches(".exe");
    let mut rest = args.iter().peekable();
    let place = match file {
        "cmd" => {
            let at = args.iter().position(|a| a.eq_ignore_ascii_case("/c"))? + 1;
            return package(args.get(at)?, &args[at + 1..]);
        }
        "npx" | "bunx" => "npm",
        "pnpm" | "yarn" if rest.peek().is_some_and(|a| *a == "dlx") => {
            rest.next();
            "npm"
        }
        "uvx" | "pipx" => {
            rest.next_if(|a| *a == "run");
            "PyPI"
        }
        "docker" | "podman" => {
            // Options that take a word, such as `-e NAME`.
            rest.next_if(|a| *a == "run")?;
            while let Some(a) = rest.next() {
                if [
                    "-e",
                    "--env",
                    "-v",
                    "--volume",
                    "--name",
                    "-p",
                    "--network",
                    "--mount",
                    "-w",
                ]
                .contains(&a.as_str())
                {
                    rest.next();
                } else if !a.starts_with('-') {
                    return Some(("Docker", a.clone()));
                }
            }
            return None;
        }
        _ => return None,
    };
    while let Some(a) = rest.next() {
        if ["--package", "-p", "--from", "--with", "--python"].contains(&a.as_str()) {
            return rest.next().map(|p| (place, p.clone()));
        }
        if !a.starts_with('-') {
            return Some((place, a.clone()));
        }
    }
    None
}

/// Splits as a terminal does, except that a `\` is just a `\`, as in the name of a folder. One at the end of a line goes on.
fn words(line: &str) -> Option<Vec<String>> {
    let line = line
        .replace("\\\r\n", " ")
        .replace("\\\n", " ")
        .replace("`\r\n", " ")
        .replace("`\n", " ");
    let (mut all, mut word, mut quote) = (vec![], None::<String>, None);
    for c in line.trim().chars() {
        match (c, quote) {
            (c, Some(q)) if c == q => quote = None,
            ('"' | '\'', None) => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            ('\n' | '\r', None) => return None,
            (c, None) if c.is_whitespace() => all.extend(word.take()),
            (c, _) => word.get_or_insert_default().push(c),
        }
    }
    all.extend(word);
    quote.is_none().then_some(all)
}

fn from_line(text: &str, notes: &mut Vec<String>) -> Is<Server> {
    let Some(all) = words(text) else {
        return no(
            "Paste one command, on one line, with a quote at both ends of a name with spaces.",
        );
    };
    let one: Vec<&str> = all.iter().map(String::as_str).collect();
    match one.as_slice() {
        [] => no(WHAT),
        ["claude" | "codex", "mcp", "add", ..] => from_their_line(&all[3..], true, notes),
        ["claude", "mcp", "add-json", name, json, ..] => {
            let v: Value = serde_json::from_str(json).map_err(|_| problem(WHAT, None))?;
            of_settings(name, &v, notes)
        }
        ["claude" | "codex", ..] => no(
            "This is a command for something else. A line that begins with “claude mcp add” or “codex mcp add” works here.",
        ),
        ["-e" | "--env" | "-H" | "--header", ..] => from_their_line(&all, false, notes),
        [
            "npm" | "pnpm" | "yarn" | "pip" | "brew" | "winget" | "git" | "curl" | "irm" | "iwr",
            ..,
        ] if !one.contains(&"dlx") => no(
            "This installs something, and Savrion never does that for you. Paste the command that starts the server.",
        ),
        // Someone types what they read: `npx -y something`.
        _ => Ok(of_program(all[0].clone(), all[1..].to_vec())),
    }
}

/// What comes after `claude mcp add` or `codex mcp add`. Not `named`: only our own `-e NAME` before a command or address.
fn from_their_line(all: &[String], named: bool, notes: &mut Vec<String>) -> Is<Server> {
    let skip = usize::from(named);
    let (mut own, mut vars, mut headers, mut url) = (vec![], vec![], vec![], None);
    let mut it = all.iter().peekable();
    let is_var = |w: &&String| {
        w.split_once('=').is_some_and(|(n, _)| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    while let Some(w) = it.next() {
        let (flag, joined) = match w.split_once('=').filter(|_| w.starts_with("--")) {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (w.as_str(), None),
        };
        let mut value = || {
            joined
                .clone()
                .or_else(|| it.next().cloned())
                .ok_or_else(|| problem(WHAT, None))
        };
        match flag {
            "--" => {
                own.extend(it.by_ref().cloned());
                break;
            }
            "-e" | "--env" => {
                vars.push(value()?);
                // Claude takes more than one after it.
                while let Some(more) = it.next_if(is_var) {
                    vars.push(more.clone());
                }
            }
            "-H" | "--header" => headers.push(value()?),
            "--url" => url = Some(value()?),
            "--bearer-token-env-var" => {
                headers.push(format!("Authorization: Bearer ${{{}}}", value()?))
            }
            "-s" | "--scope" | "-t" | "--transport" => drop(value()?),
            f if f.starts_with('-') && own.len() <= skip => {
                return no(
                    "There is an option in this line that Savrion doesn’t know. Paste only the address or the command of the server.",
                );
            }
            _ => own.push(w.clone()),
        }
    }
    let link = |w: &String| w.starts_with("http://") || w.starts_with("https://");
    let mut server = match (url, own.as_slice()) {
        (Some(url), _) => from_link(&url)?,
        (None, all) => match all.get(skip..) {
            Some([at]) if link(at) => from_link(at)?,
            Some([command, args @ ..]) => of_program(command.clone(), args.to_vec()),
            _ => return no(WHAT),
        },
    };
    if named && let Some(name) = own.first() {
        server.name = name.clone();
    }
    for v in vars {
        let (name, value) = v.split_once('=').unwrap_or((&v, ""));
        server.names.push(name.into());
        left_out(name, value, notes);
    }
    for h in headers {
        let Some((name, value)) = h.split_once(':') else {
            return no(WHAT);
        };
        header(&mut server, name.trim(), value.trim(), notes);
    }
    Ok(server)
}

fn left_out(name: &str, value: &str, notes: &mut Vec<String>) {
    if !value.is_empty() && !value.starts_with('$') {
        notes.push(format!(
            "The value of {} isn’t kept. Put it in an environment variable with that name.",
            clean(name, 60)
        ));
    }
}

/// `Authorization: Bearer ${TOKEN}` names its variable. Any other value gets a name of ours.
fn header(server: &mut Server, name: &str, value: &str, notes: &mut Vec<String>) {
    let value = value.strip_prefix("Bearer ").unwrap_or(value).trim();
    let named = value
        .strip_prefix('$')
        .map(|v| v.trim_matches(['{', '}']).to_string());
    let var = named.unwrap_or_else(|| {
        let of = format!("{}_{}", server.name, if name.eq_ignore_ascii_case("authorization") { "TOKEN" } else { name });
        let var = of.to_uppercase().replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        notes.push(format!("What you pasted for {} isn’t kept. Put it in an environment variable with the name {var}.", clean(name, 60)));
        var
    });
    server.headers.push((name.into(), var));
}

fn from_settings(text: &str, notes: &mut Vec<String>) -> Is<Server> {
    let wrong = "This piece of settings can’t be read. Paste all of it, with one server in it.";
    let whole = serde_json::from_str::<Value>(text)
        .or_else(|_| serde_json::from_str(&format!("{{{}}}", text.trim_end_matches(','))));
    let Ok(v) = whole else { return no(wrong) };
    // Only the inside of one.
    if v["command"].is_string() || v["url"].is_string() {
        return of_settings("", &v, notes);
    }
    let Some((name, one)) = only_one(&v) else {
        return no(wrong);
    };
    of_settings(&name, &Value::Object(one), notes)
}

fn of_settings(name: &str, v: &Value, notes: &mut Vec<String>) -> Is<Server> {
    let mut server = match (
        v["url"].as_str().or(v["serverUrl"].as_str()),
        v["command"].as_str(),
    ) {
        (Some(url), _) => from_link(url)?,
        (None, Some(command)) => {
            let args = v["args"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from);
            of_program(command.into(), args.collect())
        }
        _ => return no(WHAT),
    };
    if !name.is_empty() {
        server.name = name.trim().replace(' ', "-");
    }
    for (name, value) in v["env"].as_object().into_iter().flatten() {
        server.names.push(name.clone());
        left_out(name, value.as_str().unwrap_or("?"), notes);
    }
    for (name, value) in v["headers"].as_object().into_iter().flatten() {
        header(&mut server, name, value.as_str().unwrap_or_default(), notes);
    }
    Ok(server)
}

/// The whole command or address, as it will be used.
pub fn runs(s: &Server) -> String {
    match &s.runs {
        Runs::Address { url } => url.clone(),
        Runs::Program { command, args } => {
            let one = |w: &String| {
                if w.is_empty() || w.contains(' ') {
                    format!("\"{w}\"")
                } else {
                    w.clone()
                }
            };
            std::iter::once(command)
                .chain(args)
                .map(one)
                .collect::<Vec<_>>()
                .join(" ")
        }
    }
}

/// `there`: whether this computer has a variable with a name.
pub fn plan(s: &Server, mut notes: Vec<String>, there: impl Fn(&str) -> bool) -> PlugPlan {
    let (online, source) = match &s.runs {
        Runs::Address { url } => {
            let host = url
                .split_once("://")
                .map_or("", |u| u.1)
                .split('/')
                .next()
                .unwrap_or_default();
            (!is_here(host), host.to_string())
        }
        Runs::Program { command, args } => {
            if agents::from_line(&format!("\"{command}\"")).is_err()
                && !command.eq_ignore_ascii_case("cmd")
            {
                notes.push(format!(
                    "There is no program {} on this computer yet. Install that first.",
                    clean(command, 80)
                ));
            }
            let source = match package(command, args) {
                Some((place, p)) => {
                    let fixed = without_version(&p) != p && !p.ends_with("@latest")
                        || p.contains("==")
                        || p.contains("@sha256:");
                    notes.push(match fixed {
                        true => "It is downloaded the first time an agent starts it.".into(),
                        false => "It is downloaded when an agent starts it, and it can be a newer version each time.".into(),
                    });
                    format!("{place}, {}", clean(&p, 120))
                }
                None => "A program on this computer".into(),
            };
            (false, source)
        }
    };
    let mut names: Vec<String> = s
        .names
        .iter()
        .cloned()
        .chain(s.headers.iter().map(|h| h.1.clone()))
        .collect();
    names.sort();
    names.dedup();
    let command = |agent: AgentKind| match s.own_command(agent) {
        Ok(all) => PlugCommand {
            agent,
            command: line(agent, &all),
            no: None,
        },
        Err((command, why)) => PlugCommand {
            agent,
            command: command.unwrap_or_default(),
            no: Some(why),
        },
    };
    PlugPlan {
        name: s.name.clone(),
        runs: runs(s),
        online,
        source,
        names: names
            .into_iter()
            .map(|name| PlugName {
                there: there(&name),
                name,
            })
            .collect(),
        notes,
        commands: [AgentKind::Claude, AgentKind::Codex].map(command).into(),
    }
}
