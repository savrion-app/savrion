//! Agents that Savrion knows by name: each with the command that starts it in the Agent Client Protocol, and what is known
//! about whether it asks before a step. Researched on 20 December 2026; see docs/guide/agents.md for the sources.
//!
//! Only a look on the disk finds them. Nothing of them is started here.

use super::own::{find_now, words};
use protocol::{AsksFirst, KnownAgent};
use std::path::Path;

/// One agent that Savrion knows.
pub struct Known {
    /// Also the name of its logo in the window.
    pub id: &'static str,
    pub name: &'static str,
    /// The program, without `.exe` or `.cmd`.
    pub exe: &'static str,
    pub args: &'static [&'static str],
    pub asks: AsksFirst,
    /// A line for a terminal that installs it, when a package manager does. Otherwise only `link`.
    pub get: Option<&'static str>,
    /// How to sign in, in its own program.
    pub sign_in: &'static str,
    /// Its own page about this.
    pub link: &'static str,
    pub speaks: Speaks,
}

/// How Savrion talks with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaks {
    /// The Agent Client Protocol, as its own program speaks it.
    Acp,
    /// Aider has no ACP. Savrion starts `aider --message` for each message and reads what it prints: see `aider.rs`.
    Aider,
}

// One line of the table below for each agent, in the order of `Known`.
#[allow(clippy::too_many_arguments)]
const fn one(
    id: &'static str,
    name: &'static str,
    exe: &'static str,
    args: &'static [&'static str],
    asks: AsksFirst,
    get: Option<&'static str>,
    sign_in: &'static str,
    link: &'static str,
) -> Known {
    Known {
        id,
        name,
        exe,
        args,
        asks,
        get,
        sign_in,
        link,
        speaks: Speaks::Acp,
    }
}

use AsksFirst::{No, Unconfirmed, Yes};

/// Those with a Windows program and an ACP mode of their own. Claude Code, Codex and OpenCode have their own place.
pub const ALL: &[Known] = &[
    one(
        "copilot",
        "Copilot CLI",
        "copilot",
        &["--acp", "--stdio"],
        Yes,
        Some("winget install GitHub.Copilot"),
        "Type copilot in a terminal, then /login.",
        "https://docs.github.com/en/copilot/reference/acp-server",
    ),
    one(
        "antigravity",
        "Antigravity",
        "agy",
        &["acp"],
        Yes,
        Some("winget install Google.AntigravityCLI"),
        "Type agy login in a terminal.",
        "https://antigravity.google/docs/cli/acp/",
    ),
    one(
        "gemini",
        "Gemini CLI",
        "gemini",
        &["--acp"],
        Yes,
        Some("npm i -g @google/gemini-cli"),
        "Type gemini in a terminal and sign in with Google, or set GEMINI_API_KEY.",
        "https://geminicli.com/docs/cli/acp-mode/",
    ),
    one(
        "cursor",
        "Cursor CLI",
        "cursor-agent",
        &["acp"],
        Yes,
        None,
        "Type cursor-agent login in a terminal.",
        "https://cursor.com/cli",
    ),
    one(
        "grok",
        "Grok Build",
        "grok",
        &["agent", "stdio"],
        Unconfirmed,
        Some("npm i -g @xai-official/grok"),
        "Type grok login in a terminal.",
        "https://docs.grok.com/build/cli/headless-scripting",
    ),
    one(
        "qwen",
        "Qwen Code",
        "qwen",
        &["--acp"],
        Yes,
        Some("npm i -g @qwen-code/qwen-code"),
        "Type qwen in a terminal, then /auth.",
        "https://qwenlm.github.io/qwen-code-docs/en/users/integration-zed",
    ),
    one(
        "kimi",
        "Kimi Code",
        "kimi",
        &["acp"],
        Yes,
        Some("npm i -g @moonshot-ai/kimi-code"),
        "Type kimi login in a terminal.",
        "https://www.kimi.com/code/docs/en/kimi-code-cli/reference/kimi-acp",
    ),
    one(
        "kiro",
        "Kiro CLI",
        "kiro-cli",
        &["acp"],
        Yes,
        None,
        "Type kiro-cli login in a terminal.",
        "https://kiro.dev/docs/cli/acp/",
    ),
    one(
        "cline",
        "Cline CLI",
        "cline",
        &["--acp"],
        Yes,
        Some("npm i -g cline"),
        "Type cline auth in a terminal.",
        "https://docs.cline.bot/cline-cli/acp-editor-integrations",
    ),
    one(
        "goose",
        "Goose",
        "goose",
        &["acp"],
        Yes,
        None,
        "Type goose configure in a terminal and pick a provider.",
        "https://goose-docs.ai/docs/getting-started/installation",
    ),
    one(
        "vibe",
        "Mistral Vibe",
        "vibe-acp",
        &[],
        Yes,
        Some("uv tool install mistral-vibe"),
        "Type vibe in a terminal and sign in, or set MISTRAL_API_KEY.",
        "https://docs.mistral.ai/mistral-vibe/introduction",
    ),
    one(
        "kilo",
        "Kilo Code CLI",
        "kilo",
        &["acp"],
        // Its own settings let it write and run commands without asking, and Savrion's ask rules are OpenCode's names.
        // Seen in a real turn with 7.10.0.
        No,
        Some("npm i -g @kilocode/cli"),
        "Type kilo auth login in a terminal.",
        "https://kilo.ai/docs/cli",
    ),
    one(
        "duo",
        "GitLab Duo CLI",
        "duo",
        &["acp"],
        Yes,
        None,
        "Sign in with glab auth login, or set GITLAB_TOKEN.",
        "https://docs.gitlab.com/user/gitlab_duo_cli/",
    ),
    one(
        "auggie",
        "Auggie",
        "auggie",
        &["--acp"],
        Unconfirmed,
        Some("npm i -g @augmentcode/auggie"),
        "Type auggie login in a terminal.",
        "https://docs.augmentcode.com/cli/acp",
    ),
    one(
        "droid",
        "Factory Droid",
        "droid",
        &["exec", "--output-format", "acp"],
        Unconfirmed,
        Some("npm i -g droid"),
        "Type droid in a terminal, then /login.",
        "https://docs.factory.com/integrations/zed",
    ),
    one(
        "junie",
        "Junie",
        "junie",
        &["--acp=true"],
        Unconfirmed,
        None,
        "Type junie in a terminal and sign in with JetBrains.",
        "https://junie.jetbrains.com/docs/junie-cli-acp.html",
    ),
    one(
        "devin",
        "Devin CLI",
        "devin",
        &["acp"],
        Unconfirmed,
        None,
        "Type devin auth login in a terminal.",
        "https://docs.devin.ai/cli",
    ),
    one(
        "qoder",
        "Qoder CLI",
        "qoder",
        &["--acp"],
        Unconfirmed,
        None,
        "Type qoder login in a terminal.",
        "https://docs.qoder.com/cli/acp",
    ),
    one(
        "amp",
        "Amp",
        "amp-acp",
        &[],
        Unconfirmed,
        None,
        "Type amp login in a terminal.",
        "https://github.com/tao12345666333/amp-acp",
    ),
    one(
        "muse",
        "Muse Code",
        "muse",
        &["acp"],
        Unconfirmed,
        None,
        "Type muse in a terminal and sign in with Meta.",
        "https://dev.meta.ai/docs/muse-code",
    ),
    one(
        "hermes",
        "Hermes Agent",
        "hermes",
        &["acp"],
        Unconfirmed,
        None,
        "Type hermes model in a terminal and follow its ACP setup steps.",
        "https://hermesagent.com/docs/user-guide/features/acp",
    ),
    one(
        "interpreter",
        "Open Interpreter",
        "interpreter",
        &["acp"],
        // Its usual mode, workspace-write, runs commands in the folder without asking: in a real turn in Ask me, 0.0.71
        // wrote a file with `echo` unasked.
        No,
        None,
        "Type interpreter in a terminal and sign in, or set the key of a provider.",
        "https://www.openinterpreter.com/docs/terminal/acp",
    ),
    one(
        "cortex",
        "Cortex Code",
        "cortex",
        &["acp", "serve"],
        Yes,
        None,
        "Type cortex auth login in a terminal, or set up a Snowflake connection.",
        "https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-acp",
    ),
    one(
        "poolside",
        "Poolside",
        "pool",
        &["acp"],
        Yes,
        None,
        "Type pool login in a terminal, or set POOLSIDE_API_KEY.",
        "https://docs.poolside.ai/cli/agent-client-protocol",
    ),
    one(
        "bob",
        "IBM Bob",
        "bob",
        &["acp"],
        Unconfirmed,
        Some("npm i -g @ibm/bob"),
        "Type bob in a terminal and sign in with your IBMid.",
        "https://bob.ibm.com/docs/shell/getting-started/install-and-setup",
    ),
    one(
        "codebuddy",
        "CodeBuddy Code",
        "codebuddy",
        &["--acp"],
        Unconfirmed,
        Some("npm i -g @tencent-ai/codebuddy-code"),
        "Type codebuddy in a terminal and sign in, or set CODEBUDDY_API_KEY.",
        "https://www.codebuddy.ai/docs/cli/acp",
    ),
    one(
        "minimax",
        "MiniMax Code",
        "mcode",
        &["acp"],
        Unconfirmed,
        None,
        "Type mcode login in a terminal.",
        "https://github.com/MiniMax-AI/minimax-code",
    ),
    one(
        "kimchi",
        "Kimchi",
        "kimchi",
        &["--mode", "acp"],
        Unconfirmed,
        None,
        "Follow the sign-in steps of Kimchi itself.",
        "https://github.com/getkimchi/kimchi",
    ),
    one(
        "vtcode",
        "VT Code",
        "vtcode",
        &["acp"],
        Unconfirmed,
        None,
        "Type vtcode secret add with the name of your provider.",
        "https://github.com/vinhnx/VTCode",
    ),
    one(
        "stakpak",
        "Stakpak",
        "stakpak",
        &["acp"],
        Unconfirmed,
        None,
        "Type stakpak auth login in a terminal, or set STAKPAK_API_KEY.",
        "https://github.com/stakpak/agent",
    ),
    one(
        "autohand",
        "Autohand",
        "autohand",
        &["--acp"],
        Unconfirmed,
        None,
        "Follow the sign-in steps of Autohand itself.",
        "https://github.com/autohandai/code-cli",
    ),
    one(
        "corust",
        "Corust Agent",
        "corust-agent-acp",
        &[],
        Unconfirmed,
        None,
        "Follow the sign-in steps of Corust itself.",
        "https://github.com/Corust-ai/corust-agent-release",
    ),
    one(
        "crow",
        "crow-cli",
        "crow-cli",
        &["acp"],
        Unconfirmed,
        None,
        "Follow the sign-in steps of crow-cli itself.",
        "https://github.com/crow-cli/crow-cli",
    ),
    one(
        "harn",
        "Harn",
        "harn",
        &["serve", "acp"],
        Unconfirmed,
        None,
        "Follow the sign-in steps of Harn itself.",
        "https://github.com/burin-labs/harn",
    ),
    Known {
        speaks: Speaks::Aider,
        ..one(
            "aider",
            "Aider",
            "aider",
            &[],
            No,
            Some("uv tool install aider-chat"),
            "Give Aider a model and its key in .aider.conf.yml or with a key variable, such as OPENAI_API_KEY.",
            "https://aider.chat/docs/scripting.html",
        )
    },
];

impl Known {
    /// What its program needs besides the command, for its ACP mode. Only for this one program.
    pub fn env(&self) -> &'static [(&'static str, &'static str)] {
        match self.id {
            "muse" => &[("MUSE_EXPERIMENTAL_ACP", "on")],
            "vtcode" => &[("VT_ACP_ENABLED", "1"), ("VT_ACP_ZED_ENABLED", "1")],
            // Python writes to a pipe in the code page of Windows otherwise, and only in blocks.
            "aider" => &[("PYTHONIOENCODING", "utf-8"), ("PYTHONUNBUFFERED", "1")],
            _ => &[],
        }
    }

    /// The command as a person types it.
    pub fn command(&self) -> String {
        std::iter::once(self.exe)
            .chain(self.args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The known agent that a command starts: the same program name and the same words after it. A whole path counts by
/// the name of its file.
pub fn of(command: &str) -> Option<&'static Known> {
    let all = words(command)?;
    let (first, rest) = all.split_first()?;
    let stem = Path::new(first.as_str()).file_stem()?.to_string_lossy();
    let file = Path::new(first.as_str())
        .file_name()?
        .to_string_lossy()
        .to_lowercase();
    let script = file.ends_with(".exe") || file.ends_with(".cmd") || !file.contains('.');
    ALL.iter().find(|k| {
        script
            && stem.eq_ignore_ascii_case(k.exe)
            && rest.len() == k.args.len()
            && rest.iter().zip(k.args).all(|(a, b)| a == b)
    })
}

/// All that Savrion knows, and whether each is on this computer. Only looks in the folders where programs are; starts
/// nothing. `really`: false finds nothing, for a pretend Savrion.
pub fn look(really: bool) -> Vec<KnownAgent> {
    if really {
        computer::refresh();
        computer::settle();
    }
    look_with(|exe| really && find_now(exe).is_some())
}

fn look_with(there: impl Fn(&str) -> bool) -> Vec<KnownAgent> {
    ALL.iter()
        .map(|k| KnownAgent {
            id: k.id.into(),
            name: k.name.into(),
            command: k.command(),
            found: there(k.exe),
            asks: k.asks,
            get: k.get.map(Into::into),
            sign_in: k.sign_in.into(),
            link: k.link.into(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_known_by_its_program_and_its_words() {
        assert_eq!(of("copilot --acp --stdio").map(|k| k.id), Some("copilot"));
        // A whole path the way this system writes it.
        #[cfg(windows)]
        let path = r#""C:\Tools\Agy.EXE" acp"#;
        #[cfg(not(windows))]
        let path = r#""/opt/My Tools/agy" acp"#;
        assert_eq!(of(path).map(|k| k.id), Some("antigravity"));
        assert_eq!(of("vibe-acp").map(|k| k.id), Some("vibe"));
        for other in [
            "copilot --acp",
            "agy acp --yolo",
            "gemini.js --acp",
            "",
            "\"x",
        ] {
            assert!(of(other).is_none(), "{other}");
        }
        let ids: std::collections::HashSet<_> = ALL.iter().map(|k| k.id).collect();
        assert_eq!(ids.len(), ALL.len(), "each id once");
        for k in ALL {
            assert_eq!(of(&k.command()).map(|f| f.id), Some(k.id));
            assert!(k.link.starts_with("https://"));
        }
    }

    /// In real turns in Ask me, Kilo 7.10.0 and Open Interpreter 0.0.71 wrote a file without asking first.
    #[test]
    fn agents_seen_doing_steps_unasked_are_known_so() {
        for command in ["kilo acp", "interpreter acp"] {
            assert_eq!(of(command).map(|k| k.asks), Some(No), "{command}");
        }
    }

    #[test]
    fn a_look_only_asks_where_programs_are() {
        let found = look_with(|exe| exe == "qwen" || exe == "vibe-acp");
        let on: Vec<_> = found
            .iter()
            .filter(|k| k.found)
            .map(|k| k.command.as_str())
            .collect();
        assert_eq!(on, ["qwen --acp", "vibe-acp"]);
        assert!(look(false).iter().all(|k| !k.found));
    }

    #[cfg(windows)]
    #[test]
    fn a_program_is_found_by_its_name_with_exe_or_cmd() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("qwen.exe");
        std::fs::write(&exe, "MZ").unwrap();
        let found = find_now(&exe.to_string_lossy()).unwrap();
        assert_eq!(found.exe, exe);
        // A `.cmd` that only a shell understands starts nothing, so it isn't found either.
        let cmd = dir.path().join("kimi.cmd");
        std::fs::write(&cmd, "echo hi & calc.exe\r\n").unwrap();
        assert!(find_now(&cmd.to_string_lossy()).is_none());
    }
}
