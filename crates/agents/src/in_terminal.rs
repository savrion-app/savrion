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

/// From this version on Codex can stay out of its server in the background, which goes on after the terminal closed.
/// https://github.com/openai/codex/releases/tag/rust-v0.156.0
const CODEX: [u32; 2] = [0, 156];

/// Whether an agent can have this at all.
pub fn has_terminal(kind: AgentKind) -> bool {
    matches!(kind, AgentKind::Claude | AgentKind::Codex)
}

/// `how`: as for the chat itself, with the number of the chat in `resume`. `version`: of the installed program.
/// `pretend`: tests play this program as Claude Code, with this folder for its chats.
pub async fn in_terminal(
    kind: AgentKind,
    how: &Start,
    version: Option<&str>,
    pretend: Option<(PathBuf, PathBuf)>,
) -> Result<InTerminal, Problem> {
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
    let (c, name, home) = match (kind, pretend) {
        // First, so that a test can never start the real one.
        (_, Some((exe, home))) => (
            crate::claude::own_terminal(&exe, &all, &home, session),
            "Claude Code",
            home,
        ),
        (AgentKind::Codex, _) => {
            let exe = find()?;
            if !version.is_some_and(new_enough) {
                return Err(no(
                    "This needs Codex 0.156 or newer. Update Codex, and try it again.",
                ));
            }
            (
                codex(&exe, &all, session),
                "Codex",
                crate::codex::home(&all.env),
            )
        }
        (AgentKind::Claude, _) => {
            let home = crate::claude::config_folder(&all.env);
            (
                crate::claude::own_terminal(&find()?, &all, &home, session),
                "Claude Code",
                home,
            )
        }
        _ => return Err(no("This agent can't open a chat in its own terminal here.")),
    };
    Ok(taken(&c, name, home))
}

fn new_enough(version: &str) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().ok());
    let mut part = || parts.next().flatten();
    matches!((part(), part()), (Some(a), Some(b)) if [a, b] >= CODEX)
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
        ] {
            assert_eq!(new_enough(version), enough, "{version}");
        }
    }

    #[tokio::test]
    async fn other_agents_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let how = how(dir.path(), Setting::AskMe);
        for kind in [AgentKind::OpenCode, AgentKind::Fake] {
            assert!(!has_terminal(kind));
            assert!(in_terminal(kind, &how, None, None).await.is_err());
        }
    }
}
