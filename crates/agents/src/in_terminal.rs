//! The same chat in the agent's own terminal program, which the user asked for. Only for programs whose documentation says
//! how one chat is opened by its number, and that save it in a file that Savrion can read: Claude Code and Codex.
//!
//! The program asks for permission by itself there. It never starts with more freedom than the chat has, and it can't go on
//! somewhere where nobody sees it: then two programs could write in one chat.

use crate::job::{command_apart, git_guard};
use crate::*;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use tokio::process::Command;

/// What an embedded terminal starts instead of a shell.
#[derive(Debug, Clone)]
pub struct InTerminal {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(String, String)>,
    /// These don't reach it.
    pub gone: Vec<String>,
    /// As the window shows it.
    pub name: &'static str,
    /// The folder where the program keeps its chats. `old::file_of` finds this one.
    pub home: PathBuf,
}

/// How the engine is started by Claude Code, to pass on which chat is open in its terminal: `tell`.
pub const TELLS: &str = "--chat-in-terminal";

/// What the engine gives along.
#[derive(Debug, Clone)]
pub struct Ours {
    /// The engine itself, which Claude Code starts with `TELLS`.
    pub engine: PathBuf,
    /// Where that writes which chat is open: `told` reads it.
    pub told: PathBuf,
    /// Where Savrion keeps its settings and chats. An agent doesn't change them, also not in its own terminal.
    pub data: PathBuf,
    /// Tests play this program as the agent, with this folder for its chats.
    pub pretend: Option<(PathBuf, PathBuf)>,
}

/// Claude Code opened a chat in its terminal: which one, and when, in milliseconds.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Told {
    pub at: u64,
    pub session: String,
}

/// The whole work of the engine when Claude Code starts it as a hook: https://code.claude.com/docs/en/hooks#sessionstart.
/// It prints nothing, because the model would read that.
pub fn tell(file: &Path) {
    use std::io::{Read, Write};
    let mut said = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut said);
    let v: serde_json::Value = serde_json::from_str(&said).unwrap_or_default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let (Some(session), Ok(now)) = (v["session_id"].as_str(), now) else {
        return;
    };
    let told = Told {
        at: now.as_millis() as u64,
        session: session.into(),
    };
    let line = serde_json::to_string(&told).unwrap_or_default() + "\n";
    // The engine made this file. Without it nobody listens anymore.
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(file) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// What `tell` wrote so far.
pub fn told(file: &Path) -> Vec<Told> {
    let all = std::fs::read_to_string(file).unwrap_or_default();
    all.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// From this version on Claude Code starts a hook without a shell in between, so that nothing in a path can go wrong.
/// https://code.claude.com/docs/en/changelog
const HOOKS: [u32; 3] = [2, 1, 139];

/// The settings of Claude Code for this terminal. Those of the user stay, and lists are put together.
fn settings(ours: &Ours, version: Option<&str>) -> String {
    // As Claude Code writes a whole path in a rule: `//c/Users/...`.
    let data = ours.data.to_string_lossy().replace('\\', "/");
    let data = data.strip_prefix("//?/").unwrap_or(&data);
    let data = match data.split_once(":/") {
        Some((drive, rest)) => format!("/{}/{rest}", drive.to_lowercase()),
        None => data.into(),
    };
    let mut plain = String::new();
    for c in data.chars() {
        if "[]*?!#".contains(c) {
            plain.push('\\');
        }
        plain.push(c);
    }
    // Not the whole folder: the copies of tasks are in it, and one of those is where the agent works.
    let deny = ["*.json", "*.jsonl", "*.db", "chats/**"].map(|f| format!("Edit(/{plain}/{f})"));
    let mut all = serde_json::json!({ "permissions": { "deny": deny } });
    if ours.pretend.is_some() || version.is_some_and(|v| at_least(v, &HOOKS)) {
        let hook = serde_json::json!({
            "type": "command", "command": ours.engine, "args": [TELLS, ours.told], "timeout": 10,
        });
        all["hooks"] = serde_json::json!({ "SessionStart": [{ "hooks": [hook] }] });
    }
    all.to_string()
}

/// From this version on Codex can stay out of its server in the background, which goes on after the terminal closed.
/// https://github.com/openai/codex/releases/tag/rust-v0.156.0
const CODEX: [u32; 3] = [0, 156, 0];

/// Whether an agent can have this at all.
pub fn has_terminal(kind: AgentKind) -> bool {
    matches!(kind, AgentKind::Claude | AgentKind::Codex)
}

/// `how`: as for the chat itself, with the number of the chat in `resume`. `version`: of the installed program.
pub async fn in_terminal(
    kind: AgentKind,
    how: &Start,
    version: Option<&str>,
    ours: &Ours,
) -> Result<InTerminal, Problem> {
    crate::ready().await;
    let no = |text: &str| problem(ProblemKind::Other, text, None);
    let session = how.resume.as_deref().unwrap_or_default();
    let cwd =
        std::path::absolute(&how.cwd).map_err(|_| no("The folder of this chat isn't there."))?;
    let link = match kind {
        AgentKind::Codex => crate::codex::leads_out(&cwd),
        _ => crate::step::leaves(&cwd),
    };
    if let Some(link) = link {
        let text = format!(
            "{link} in this folder leads to a place outside of it. The agent would read what's there without asking. \
             Remove that link first."
        );
        return Err(no(&text));
    }
    let find = || {
        let text = format!("{} isn't installed on this computer.", crate::name(kind));
        crate::installed::find(kind).ok_or_else(|| problem(ProblemKind::AgentMissing, &text, None))
    };
    let mut all = how.clone();
    (all.cwd, all.env) = (cwd.clone(), how.env.clone());
    all.env.extend(git_guard(&cwd, how.real).await);
    // The pretend one is always first, so that a test can't start the real one.
    let program = |home: PathBuf| -> Result<(PathBuf, PathBuf), Problem> {
        match &ours.pretend {
            Some(one) => Ok(one.clone()),
            None => Ok((find()?, home)),
        }
    };
    let (c, name, home) = match kind {
        AgentKind::Codex => {
            let (exe, home) = program(crate::codex::home(&all.env))?;
            if ours.pretend.is_some() {
                let home = home.to_string_lossy().into_owned();
                all.env.push(("CODEX_HOME".into(), home));
            } else if !version.is_some_and(|v| at_least(v, &CODEX)) {
                return Err(no(
                    "This needs Codex 0.156 or newer. Update Codex, and try it again.",
                ));
            }
            (codex(&exe, &all, session), "Codex", home)
        }
        _ if kind == AgentKind::Claude || ours.pretend.is_some() => {
            let (exe, home) = program(crate::claude::config_folder(&all.env))?;
            let mut c = crate::claude::own_terminal(&exe, &all, &home, session);
            c.arg("--settings").arg(settings(ours, version));
            (c, "Claude Code", home)
        }
        _ => return Err(no("This agent can't open a chat in its own terminal here.")),
    };
    Ok(taken(&c, name, home))
}

fn at_least(version: &str, least: &[u32; 3]) -> bool {
    // `0.156.0-alpha.1` is before 0.156.0, and good enough here.
    let number = |p: &str| {
        let end = p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len());
        p[..end].parse::<u32>().ok()
    };
    let parts: Option<Vec<u32>> = version.split('.').take(3).map(number).collect();
    parts.is_some_and(|p| p.len() == 3 && p[..] >= least[..])
}

fn taken(c: &Command, name: &'static str, home: PathBuf) -> InTerminal {
    let c = c.as_std();
    let text = |s: &OsStr| s.to_string_lossy().into_owned();
    let (mut env, mut gone) = (vec![], vec![]);
    for (k, v) in c.get_envs() {
        match v {
            Some(v) => env.push((text(k), text(v))),
            None => gone.push(text(k)),
        }
    }
    InTerminal {
        program: c.get_program().into(),
        args: c.get_args().map(Into::into).collect(),
        env,
        gone,
        name,
        home,
    }
}

/// `codex resume <id>`. https://learn.chatgpt.com/docs/developer-commands?surface=cli
fn codex(exe: &Path, how: &Start, session: &str) -> Command {
    let quoted = |s: &str| serde_json::Value::from(s).to_string();
    let mut c = command_apart(exe);
    c.args(["resume", session, "--no-daemon", "--cd"])
        .arg(&how.cwd);
    // Ask me: every change waits for a yes. Codex itself only knows this for the whole folder.
    let (sandbox, asks) = match how.setting {
        Setting::PlanFirst | Setting::AskMe => ("read-only", "on-request"),
        Setting::Automatic => ("workspace-write", "on-request"),
        Setting::OnItsOwn => ("danger-full-access", "never"),
    };
    c.args(["--sandbox", sandbox, "--ask-for-approval", asks]);
    if let Some(model) = &how.model {
        c.args(["--model", model]);
    }
    if let Some(effort) = how.effort {
        let set = quoted(crate::chat::effort_name(effort));
        c.arg("-c").arg(format!("model_reasoning_effort={set}"));
    }
    for set in crate::codex::git_settings(&how.env) {
        c.arg("-c").arg(set);
    }
    crate::accounts::give(&mut c, &how.env);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: &str = "c3f343cc-8b2b-4dde-a07e-3d389aab03ba";

    fn how(cwd: &Path, setting: Setting) -> Start {
        Start {
            cwd: cwd.into(),
            real: true,
            setting,
            model: Some("sonnet".into()),
            effort: Some(Effort::High),
            resume: Some(CHAT.into()),
            fork: false,
            at: None,
            aside: false,
            plugs: Default::default(),
            money: false,
            said: vec![],
            env: account_env(AgentKind::Claude, Path::new("C:/other")),
        }
    }

    fn line(t: &InTerminal) -> String {
        let all: Vec<_> = t.args.iter().map(|a| a.to_string_lossy()).collect();
        all.join(" ")
    }

    fn ours() -> Ours {
        Ours {
            engine: "C:/my apps/engine.exe".into(),
            told: "C:/data/in-terminal/T".into(),
            data: r"C:\Users\me\Data [1]".into(),
            pretend: None,
        }
    }

    #[test]
    fn claude_says_which_chat_is_open_and_leaves_our_settings_alone() {
        let set = |version: Option<&str>| -> serde_json::Value {
            serde_json::from_str(&settings(&ours(), version)).unwrap()
        };
        let new = set(Some("2.1.139"));
        let hook = &new["hooks"]["SessionStart"][0]["hooks"][0];
        // Without a shell, so a space in a path does nothing.
        assert_eq!(hook["command"], "C:/my apps/engine.exe");
        assert_eq!(
            hook["args"],
            serde_json::json!([TELLS, "C:/data/in-terminal/T"])
        );
        // An older one would start the engine without these words.
        for old in [Some("2.1.138"), Some("odd"), None] {
            assert!(set(old).get("hooks").is_none(), "{old:?}");
            assert_eq!(set(old)["permissions"], new["permissions"]);
        }
        let deny = new["permissions"]["deny"].as_array().unwrap();
        assert!(
            deny.contains(&r"Edit(//c/Users/me/Data \[1\]/*.json)".into()),
            "{deny:?}"
        );
        assert!(!deny.iter().any(|d| d.as_str().unwrap().contains("copies")));
    }

    #[test]
    fn a_chat_never_opens_with_more_freedom_than_it_has() {
        let dir = tempfile::tempdir().unwrap();
        for (setting, claude, codex_has) in [
            (
                Setting::PlanFirst,
                "plan",
                "read-only --ask-for-approval on-request",
            ),
            (
                Setting::AskMe,
                "default",
                "read-only --ask-for-approval on-request",
            ),
            (
                Setting::Automatic,
                "acceptEdits",
                "workspace-write --ask-for-approval on-request",
            ),
            (
                Setting::OnItsOwn,
                "bypassPermissions",
                "danger-full-access --ask-for-approval never",
            ),
        ] {
            let how = how(dir.path(), setting);
            let c = crate::claude::own_terminal(Path::new("claude"), &how, dir.path(), CHAT);
            let t = taken(&c, "Claude Code", dir.path().into());
            let said = line(&t);
            assert!(said.starts_with(&format!("--resume {CHAT} ")), "{said}");
            assert!(
                said.contains(&format!("--permission-mode={claude} ")),
                "{said}"
            );
            assert!(said.contains("--setting-sources=user"), "{said}");
            assert!(
                said.contains("--model=sonnet") && said.contains("--effort=high"),
                "{said}"
            );
            let has = |k: &str, v: &str| t.env.iter().any(|(a, b)| a == k && b == v);
            assert!(has("CLAUDE_CONFIG_DIR", "C:/other"), "the same account");
            assert!(
                has("CLAUDE_CODE_DISABLE_AGENT_VIEW", "1"),
                "nothing goes on unseen"
            );
            assert!(
                !t.env.iter().any(|(k, _)| k.starts_with("SAVRION")),
                "{:?}",
                t.env
            );
            // It's a real terminal, and says so itself.
            assert!(t.gone.iter().any(|k| k == "CLAUDE_CODE_ENTRYPOINT"));
            assert!(t.gone.iter().any(|k| k == "ANTHROPIC_API_KEY"));

            let t = taken(
                &codex(Path::new("codex"), &how, CHAT),
                "Codex",
                dir.path().into(),
            );
            let said = line(&t);
            assert!(
                said.starts_with(&format!("resume {CHAT} --no-daemon --cd ")),
                "{said}"
            );
            assert!(
                said.contains(&format!("--sandbox {codex_has} --model sonnet")),
                "{said}"
            );
            assert!(said.contains("model_reasoning_effort=\"high\""), "{said}");
        }
    }

    #[test]
    fn codex_needs_a_version_that_can_stay_out_of_the_background() {
        for (version, enough) in [
            ("0.155.9", false),
            ("0.156.0", true),
            ("0.179.0-alpha.1", true),
            ("1.0.0", true),
            ("odd", false),
            ("0.156", false),
        ] {
            assert_eq!(at_least(version, &CODEX), enough, "{version}");
        }
    }

    #[tokio::test]
    async fn other_agents_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let how = how(dir.path(), Setting::AskMe);
        for kind in [AgentKind::OpenCode, AgentKind::Fake] {
            assert!(!has_terminal(kind));
            assert!(in_terminal(kind, &how, None, &ours()).await.is_err());
        }
    }
}
