//! What Savrion knows of OpenCode, read in its source and tried with 1.19.6.
//!
//! By itself OpenCode does most steps without asking. So we tell it to ask for every one, in its environment and not in
//! any file of the user. Its models, sign-ins and keys stay in its own files: we never open those.

use super::own::Program;
use crate::*;
use serde_json::{Value, json};

pub(super) const ARGS: [&str; 1] = ["acp"];

/// Every tool that reaches something. Named one by one, because a rule of the user for one tool would win over `*`.
const ASKS: [&str; 13] = [
    "read",
    "edit",
    "write",
    "glob",
    "grep",
    "list",
    "bash",
    "webfetch",
    "websearch",
    "codesearch",
    "lsp",
    "external_directory",
    "doom_loop",
];
/// Its own bookkeeping, and reading a skill.
const FREE: [&str; 3] = ["todowrite", "todoread", "skill"];
/// Tools it has for itself that aren't a step for the user.
pub(super) const INTERNAL: [&str; 3] = ["todowrite", "todoread", "invalid"];

fn rules(plan: bool) -> Value {
    let mut all = serde_json::Map::new();
    // The last rule that fits counts.
    all.insert("*".into(), "ask".into());
    all.extend(ASKS.map(|t| (t.to_string(), json!("ask"))));
    all.extend(FREE.map(|t| (t.to_string(), json!("allow"))));
    // A helper of OpenCode asks in a conversation of its own, and over ACP nobody ever hears that question: it would wait
    // forever. Seen with 1.19.6. Without this tool the model does the work itself.
    all.insert("task".into(), "deny".into());
    if plan {
        for tool in ["edit", "write", "bash"] {
            all.insert(tool.into(), "deny".into());
        }
    }
    all.into()
}

/// The shell for its commands, so that we know how to read them: PowerShell, which it takes by itself on Windows too.
fn shell() -> Option<PathBuf> {
    cfg!(windows).then(crate::acp::term::powershell).flatten()
}

/// `through`: the way to a model of OpenRouter, and which one.
pub(super) fn env(through: Option<&(Through, String)>) -> Vec<(String, String)> {
    let mut config = json!({
        "permission": rules(false),
        "agent": { "build": { "permission": rules(false) }, "plan": { "permission": rules(true) } },
        "autoupdate": false,
        // After a no the turn ends. Then we tell the model why, which OpenCode can't.
        "experimental": { "continue_loop_on_deny": false },
    });
    if let Some((way, model)) = through {
        config["provider"] = way.opencode(model);
    }
    if let Some(shell) = shell() {
        config["shell"] = shell.to_string_lossy().into();
    }
    [
        ("OPENCODE_CONFIG_CONTENT", config.to_string()),
        ("OPENCODE_PERMISSION", rules(false).to_string()),
        // The settings of a project can start programs without asking, and the agent can change that file.
        ("OPENCODE_DISABLE_PROJECT_CONFIG", "1".into()),
        // Several at once would replace the same program under each other.
        ("OPENCODE_DISABLE_AUTOUPDATE", "1".into()),
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into()
}

/// The choice that OpenCode makes itself, from its own settings.
pub(super) const OWN_CHOICE: &str = "default";

pub(super) async fn check(info: &mut AgentInfo, program: &Program) {
    let ask = |args: &'static [&'static str]| {
        let mut c = crate::job::command(&program.exe);
        c.args(args)
            .envs(env(None))
            .current_dir(std::env::temp_dir());
        super::output(c)
    };
    let (version, models) = tokio::join!(ask(&["--version"]), ask(&["models", "--verbose"]));
    let version = version.unwrap_or_default();
    let version = version
        .split_whitespace()
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()));
    info.version = version.map(Into::into);
    info.old = version.and_then(|v| crate::old(AgentKind::OpenCode, v));
    info.models = self::models(&models.unwrap_or_default());
}

/// Each model is a line with its id, and then what OpenCode knows of it as JSON.
fn models(said: &str) -> Vec<Model> {
    let mut all = vec![];
    let mut rest = said;
    while let Some((line, after)) = rest.split_once('\n') {
        rest = after;
        let id = line.trim();
        if !id.contains('/') || id.contains(char::is_whitespace) || id.starts_with(['{', '}', '"'])
        {
            continue;
        }
        let mut about = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        let known = about.next().and_then(Result::ok).filter(Value::is_object);
        let known = known
            .inspect(|_| rest = &rest[about.byte_offset()..])
            .unwrap_or_default();
        // It can't work without tools.
        if known["capabilities"]["toolcall"] == false {
            continue;
        }
        let variants = known["variants"].as_object().into_iter().flatten();
        let mut efforts: Vec<Effort> = variants
            .filter_map(|(name, _)| super::effort(name))
            .collect();
        efforts.sort_by_key(|e| *e as u8);
        efforts.dedup();
        let name = known["name"].as_str().unwrap_or(id);
        // The same model can come from several companies.
        let from = id.split('/').next().unwrap_or_default();
        all.push(Model {
            id: id.into(),
            name: format!("{} ({from})", one_line(name)),
            efforts,
            default: false,
        });
    }
    if !all.is_empty() {
        let own = Model {
            id: OWN_CHOICE.into(),
            name: "Set in OpenCode".into(),
            efforts: vec![],
            default: true,
        };
        all.insert(0, own);
    }
    all
}

/// What the project tells agents. OpenCode doesn't read it itself, because we switched off what is in the project.
pub(super) fn project_rules(root: &std::path::Path) -> Option<String> {
    ["AGENTS.md", "CLAUDE.md"].into_iter().find_map(|name| {
        let crate::step::Place::Inside(_, file) = crate::step::find(root, root, name) else {
            return None;
        };
        let small = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 256 << 10);
        let text = std::fs::read_to_string(file)
            .ok()
            .filter(|t| small && !t.trim().is_empty())?;
        Some(format!(
            "The instructions of this project, from its {name}:\n\n{text}"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_for_everything_that_reaches_something() {
        let build = rules(false);
        assert_eq!(build.as_object().unwrap().keys().next().unwrap(), "*");
        assert!(ASKS.iter().all(|t| build[t] == "ask") && build["task"] == "deny");
        assert_eq!(rules(true)["bash"], "deny");
    }

    #[test]
    fn its_list_of_models_is_read() {
        let said = "opencode/big-pickle\n{\n  \"name\": \"Big Pickle\",\n  \"capabilities\": { \"toolcall\": true },\n  \
                    \"variants\": { \"high\": {}, \"low\": {}, \"odd\": {} }\n}\nopenrouter/z/glm\n{\n \"name\": \"GLM\"\n}\n\
                    x/words\n{ \"capabilities\": { \"toolcall\": false } }\nplain/one\n";
        let all = models(said);
        let ids: Vec<&str> = all.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "default",
                "opencode/big-pickle",
                "openrouter/z/glm",
                "plain/one"
            ]
        );
        assert_eq!(all[1].efforts, [Effort::Low, Effort::High]);
        assert_eq!(all[2].name, "GLM (openrouter)");
        assert!(models("").is_empty());
    }
}
