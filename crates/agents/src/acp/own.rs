//! What starts an agent: OpenCode from where its installer put it, and the agents that the user added from the command
//! that they typed. No shell ever reads that command.

use super::{known, opencode};
use crate::*;
use std::path::Path;

/// An agent that the user added.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub id: AcpId,
    pub name: String,
    pub command: String,
    /// It once did a step without asking first, while Savrion wanted it to ask.
    pub unasked: bool,
}

static OWN: Mutex<Vec<Own>> = Mutex::new(Vec::new());
/// Those that did a step without asking first since Savrion started.
static UNASKED: Mutex<Vec<AgentKind>> = Mutex::new(Vec::new());

/// Told at once of an agent that did a step without asking first, so that it's kept on disk before anything else
/// happens. A hook that answers false is gone and is dropped.
type Hook = Box<dyn Fn(AgentKind) -> bool + Send + Sync>;
static HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());

/// The engine keeps the flag on disk with this, and tells the window.
pub fn on_unasked(hook: impl Fn(AgentKind) -> bool + Send + Sync + 'static) {
    let mut all = HOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    all.push(Box::new(hook));
}

/// It did a step without asking first, while Savrion wanted a question.
pub fn saw_unasked(kind: AgentKind) {
    let new = {
        let mut all = UNASKED.lock().unwrap_or_else(PoisonError::into_inner);
        let new = !all.contains(&kind);
        if new {
            all.push(kind);
        }
        new
    };
    if new {
        let mut hooks = HOOKS.lock().unwrap_or_else(PoisonError::into_inner);
        hooks.retain(|hook| hook(kind));
    }
}

/// Whether it ever did a step without asking first. The engine keeps that on disk.
pub fn did_unasked(kind: AgentKind) -> bool {
    let now = UNASKED.lock().unwrap_or_else(PoisonError::into_inner);
    now.contains(&kind) || matches!(kind, AgentKind::Acp(id) if own(id).is_some_and(|o| o.unasked))
}

/// Whether Savrion can hold each step of it until the user's yes: its makers say it asks first, and it never did a step
/// without asking.
pub fn asks_first(kind: AgentKind) -> bool {
    match kind {
        AgentKind::OpenCode => true,
        AgentKind::Acp(_) => {
            known_of(kind).is_some_and(|k| k.asks == AsksFirst::Yes) && !did_unasked(kind)
        }
        _ => false,
    }
}

/// The agent that Savrion knows behind one that the user added.
pub(super) fn known_of(kind: AgentKind) -> Option<&'static known::Known> {
    match kind {
        AgentKind::Acp(id) => own(id).and_then(|o| known::of(&o.command)),
        _ => None,
    }
}

/// From now on these are the agents of the user.
pub fn use_own(all: Vec<Own>) {
    *OWN.lock().unwrap_or_else(PoisonError::into_inner) = all;
}

fn own(id: AcpId) -> Option<Own> {
    let all = OWN.lock().unwrap_or_else(PoisonError::into_inner);
    all.iter().find(|o| o.id == id).cloned()
}

/// The name of an agent as people write it. One that was taken out has only its id left.
pub fn name(kind: AgentKind) -> String {
    match kind {
        AgentKind::Claude => "Claude Code".into(),
        AgentKind::Codex => "Codex".into(),
        AgentKind::OpenCode => "OpenCode".into(),
        AgentKind::Fake => "The test agent".into(),
        AgentKind::Acp(id) => own(id).map_or_else(|| id.text().into(), |o| one_line(&o.name)),
    }
}

/// A program with what goes along.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub exe: PathBuf,
    pub args: Vec<String>,
}

pub(super) fn program(kind: AgentKind) -> Result<Program, Problem> {
    let missing = |text: &str| problem(ProblemKind::AgentMissing, text, None);
    // Only called where nobody waits for this thread.
    computer::refresh();
    computer::settle();
    match kind {
        AgentKind::OpenCode => crate::installed::find(kind)
            .map(|exe| Program {
                exe,
                args: opencode::ARGS.map(Into::into).into(),
            })
            .ok_or_else(|| missing("OpenCode isn't installed on this computer.")),
        AgentKind::Acp(id) => {
            let own = own(id).ok_or_else(|| missing("This agent isn't in Settings anymore."))?;
            from_line(&own.command)
        }
        _ => Err(missing("This agent has another way to start.")),
    }
}

/// What a line starts, without a shell: the first word is a program, or the name of one that a terminal would find.
pub fn from_line(line: &str) -> Result<Program, Problem> {
    let wrong = |text: String| problem(ProblemKind::AgentMissing, &text, None);
    let mut words = words(line)
        .ok_or_else(|| {
            wrong(
                "Write the command on one line, with a quote at both ends of a name with spaces."
                    .into(),
            )
        })?
        .into_iter();
    let first = words
        .next()
        .ok_or_else(|| wrong("Write the command that starts the agent.".into()))?;
    let mut found = find(&first).ok_or_else(|| {
        wrong(format!(
            "There is no program “{}” on this computer. Install it first, or write its whole path.",
            one_line(&first)
        ))
    })?;
    found.args.extend(words);
    Ok(found)
}

/// Splits at spaces, except between double quotes. A `\` is just a `\`, as in the name of a folder.
pub(super) fn words(line: &str) -> Option<Vec<String>> {
    if line.chars().any(char::is_control) {
        return None;
    }
    let (mut all, mut word, mut quoted) = (vec![], None::<String>, false);
    for c in line.trim().chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            ' ' if !quoted => all.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    all.extend(word);
    (!quoted).then_some(all)
}

/// The program behind a name or a whole path. Never from a folder where an agent can write.
pub(super) fn find(name: &str) -> Option<Program> {
    computer::refresh();
    find_now(name)
}

/// The same, without first reading again where Windows keeps programs.
pub(super) fn find_now(name: &str) -> Option<Program> {
    let plain = |exe: PathBuf| Program { exe, args: vec![] };
    let path = Path::new(name);
    let there = |p: &Path| computer::runs(p) && computer::allowed(p);
    if !cfg!(windows) {
        let whole = path
            .is_absolute()
            .then(|| path.to_path_buf())
            .filter(|p| there(p));
        return whole
            .or_else(|| computer::find(name, crate::installed::folders()))
            .map(plain);
    }
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let known = matches!(end.as_deref(), Some("exe" | "cmd" | "bat" | "com"));
    let names = match known {
        true => vec![name.to_string()],
        false => vec![format!("{name}.exe"), format!("{name}.cmd")],
    };
    let folders = computer::folders()
        .into_iter()
        .chain(crate::installed::folders());
    let files: Vec<PathBuf> = match path.is_absolute() {
        true => names.iter().map(PathBuf::from).collect(),
        // A name with a folder in it counts from somewhere, and nobody can tell from where.
        false if name.contains(['/', '\\', ':']) => return None,
        false => folders
            .flat_map(|f| names.iter().map(move |n| f.join(n)).collect::<Vec<_>>())
            .collect(),
    };
    files.into_iter().filter(|f| there(f)).find_map(|f| {
        let script = f
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        match script {
            true => behind(&f).or_else(|| newest_version(&f)),
            false => Some(plain(f)),
        }
    })
}

/// What a small `.cmd` of npm, pnpm, Yarn or Bun starts: a program, or a script for Node. Any other `.cmd` needs a shell,
/// so it starts nothing.
fn behind(cmd: &Path) -> Option<Program> {
    if std::fs::metadata(cmd).ok()?.len() > 64 << 10 {
        return None;
    }
    let text = String::from_utf8_lossy(&std::fs::read(cmd).ok()?).into_owned();
    let folder = cmd.parent()?;
    let quoted = text.lines().flat_map(|l| l.split('"').skip(1).step_by(2));
    let file = |part: &str| {
        let part = part.replace('/', "\\");
        // Also as `SET "NPX_CLI_JS=%~dp0\node_modules\..."`.
        let at = ["%~dp0", "%dp0%"]
            .iter()
            .find_map(|p| Some(part.find(p)? + p.len()))?;
        let path = folder.join(part[at..].trim_start_matches('\\'));
        let fine =
            !path.to_string_lossy().contains('%') && path.is_file() && computer::allowed(&path);
        fine.then(|| std::path::absolute(path).ok()).flatten()
    };
    let files: Vec<PathBuf> = quoted.filter_map(file).collect();
    let is = |p: &Path, ends: &[&str]| {
        p.extension()
            .is_some_and(|e| ends.contains(&e.to_string_lossy().to_lowercase().as_str()))
    };
    let called = |p: &Path, name: &str| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(name))
    };
    // npm writes `SET "_prog=node"` for a script whose first line asks for Node, also one without an ending, like
    // `bin/cline` of Cline 3.0.77.
    let lower = text.to_lowercase();
    let for_node = lower.contains("\"_prog=node\"") || lower.contains("\"_prog=%dp0%\\node.exe\"");
    let plain = |p: &Path| for_node && p.extension().is_none();
    let scripts: Vec<&PathBuf> = files
        .iter()
        .filter(|p| is(p, &["js", "mjs", "cjs"]) || plain(p))
        .collect();
    let its = cmd.file_stem()?.to_string_lossy().to_lowercase();
    if let Some(script) = scripts.iter().find(|p| called(p, &its)).or(scripts.last()) {
        let near = folder.join("node.exe");
        let node = match near.is_file() && computer::allowed(&near) {
            true => near,
            false => computer::find("node.exe", crate::installed::folders())?,
        };
        return Some(Program {
            exe: node,
            args: vec![script.to_string_lossy().into_owned()],
        });
    }
    let exe = files
        .into_iter()
        .find(|p| is(p, &["exe"]) && !called(p, "node"))?;
    Some(Program { exe, args: vec![] })
}

/// Cursor CLI puts a `cursor-agent.cmd` in PATH that starts PowerShell with `cursor-agent.ps1`, which runs the newest
/// `versions\<date>-<commit>\index.js` beside it with the `node.exe` there. Savrion starts that one itself, as the script
/// would. Seen with Cursor CLI 2026.12.15.
fn newest_version(cmd: &Path) -> Option<Program> {
    let ps1 = cmd.with_extension("ps1");
    let name = ps1.file_name()?.to_string_lossy().to_lowercase();
    let text = std::fs::read(cmd).ok().filter(|t| t.len() <= 64 << 10)?;
    if !ps1.is_file()
        || !String::from_utf8_lossy(&text)
            .to_lowercase()
            .contains(&name)
    {
        return None;
    }
    // `2026.12.15-99da7c2`, also with a time between: as the script reads it, by its date.
    let date = |name: &str| -> Option<u32> {
        let (date, rest) = name.split_once('-')?;
        let parts: Vec<u32> = date
            .split('.')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        let [y, m, d] = parts[..] else { return None };
        let commit = rest.rsplit('-').next()?;
        let fine = !commit.is_empty() && commit.chars().all(|c| c.is_ascii_hexdigit());
        fine.then_some(y * 10_000 + m * 100 + d)
    };
    let versions = std::fs::read_dir(cmd.parent()?.join("versions")).ok()?;
    let (_, _, dir) = versions
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Some((date(&name)?, name, e.path()))
        })
        .filter(|(.., p)| p.join("node.exe").is_file() && p.join("index.js").is_file())
        .max()?;
    let (node, script) = (dir.join("node.exe"), dir.join("index.js"));
    (computer::allowed(&node) && computer::allowed(&script)).then(|| Program {
        exe: node,
        args: vec![script.to_string_lossy().into_owned()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_becomes_words_without_a_shell() {
        let is = |line: &str, all: &[&str]| assert_eq!(words(line).unwrap(), all, "{line}");
        is(
            r#" "C:\My tools\a.exe" --acp "" x"#,
            &[r"C:\My tools\a.exe", "--acp", "", "x"],
        );
        is(
            "a & calc | b > c %PATH%",
            &["a", "&", "calc", "|", "b", ">", "c", "%PATH%"],
        );
        assert!(words("a \"b").is_none() && words("a\nb").is_none());
        assert_eq!(from_line("  ").unwrap_err().kind, ProblemKind::AgentMissing);
        assert!(from_line("surely-not-there --acp").is_err());
        assert!(
            from_line(r"tools\agent.exe").is_err(),
            "nobody knows from where"
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_small_cmd_of_an_installer_is_read_and_never_run() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, text: &str| {
            let file = dir.path().join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        };
        let node = put("node.exe", "MZ");
        let script = put("node_modules/agent/dist/index.js", "");
        let npm = "IF EXIST \"%dp0%\\node.exe\" (\r\n SET \"_prog=%dp0%\\node.exe\"\r\n)\r\n\
                   \"%_prog%\"  \"%dp0%\\node_modules\\agent\\dist\\index.js\" %*\r\n";
        let found = from_line(&format!("\"{}\" --acp", put("agent.cmd", npm).display())).unwrap();
        assert_eq!(found.exe, node);
        assert_eq!(
            (Path::new(&found.args[0]), found.args[1].as_str()),
            (script.as_path(), "--acp")
        );

        // npx names another script first.
        put("node_modules/npm/bin/npm-prefix.js", "");
        let npx = put("node_modules/npm/bin/npx-cli.js", "");
        let text = "SET \"NPM_PREFIX_JS=%~dp0\\node_modules\\npm\\bin\\npm-prefix.js\"\r\n\
                    SET \"NPX_CLI_JS=%~dp0\\node_modules\\npm\\bin\\npx-cli.js\"\r\n";
        let found = find(&put("npx.cmd", text).to_string_lossy()).unwrap();
        assert_eq!(Path::new(&found.args[0]), npx);

        // A script for Node without an ending, as npm puts it in PATH for Cline 3.0.77.
        let cline = put("node_modules/cline/bin/cline", "#!/usr/bin/env node\n");
        let shim = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\n\
                    CALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  \
                    SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || \
                    title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\cline\\bin\\cline\" %*\r\n";
        let found = from_line(&format!("\"{}\" --acp", put("cline.cmd", shim).display())).unwrap();
        assert_eq!(found.exe, node);
        assert_eq!(
            (Path::new(&found.args[0]), found.args[1].as_str()),
            (cline.as_path(), "--acp")
        );
        // The same file for another program, such as `sh`, isn't a script for Node.
        let sh = shim
            .replace("SET \"_prog=node\"", "SET \"_prog=sh\"")
            .replace("node.exe", "sh.exe");
        assert!(find(&put("other.cmd", &sh).to_string_lossy()).is_none());

        // Cursor CLI: its launcher runs the newest version with its own Node, through PowerShell.
        let launcher = "@echo off\r\nset \"SCRIPT_DIR=%~dp0\"\r\n%SystemRoot%\\System32\\WindowsPowerShell\\v1.0\\\
                        powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"%SCRIPT_DIR%\\cursor-agent.ps1\" %*\r\n";
        let cursor = put("cursor/cursor-agent.cmd", launcher);
        assert!(
            find(&cursor.to_string_lossy()).is_none(),
            "no script beside it"
        );
        put("cursor/cursor-agent.ps1", "");
        for version in ["2026.9.30-abc123", "2026.12.15-99da7c2", "2026.12.2-ffff"] {
            put(&format!("cursor/versions/{version}/node.exe"), "MZ");
            put(&format!("cursor/versions/{version}/index.js"), "");
        }
        put("cursor/versions/2027.1.1-staged.new/node.exe", "MZ");
        put("cursor/versions/2027.1.1-staged.new/index.js", "");
        put("cursor/versions/2027.2.2-nonode/index.js", "");
        let found = from_line(&format!("\"{}\" acp", cursor.display())).unwrap();
        let newest = dir.path().join("cursor/versions/2026.12.15-99da7c2");
        assert_eq!(found.exe, newest.join("node.exe"));
        assert_eq!(
            (Path::new(&found.args[0]), found.args[1].as_str()),
            (newest.join("index.js").as_path(), "acp")
        );

        // Anything else would need a shell.
        assert!(find(&put("own.cmd", "echo hi & calc.exe\r\n").to_string_lossy()).is_none());
    }
}
