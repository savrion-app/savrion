//! Claude Code on another computer of the user. The talk is the same as here, over the pipe of `ssh`, so its questions and
//! Stop work as here. It uses the settings, sign-in and instructions of that computer.

use super::*;
use crate::chat::picture_block;
use crate::there::{self, There};

const AGENT: &str = "Claude Code";

pub(crate) async fn start(mut how: Start, there: &There) -> Result<Session, Problem> {
    // The skills and tool servers of here stay here: a server can have a password in it.
    how.plugs = Plugs::default();
    let mut args: Vec<String> = TALK.map(String::from).into();
    args.extend(["--settings".into(), settings(&how.plugs)]);
    args.push(format!("--permission-mode={}", mode_name(how.setting)));
    // As here: it reads the CLAUDE.md of the project, without its settings.
    args.extend(["--add-dir".into(), there.folder.clone()]);
    let alone = match how.setting {
        Setting::OnItsOwn => crate::ALONE,
        _ => "",
    };
    args.extend([
        "--append-system-prompt".into(),
        format!("{alone}{}", crate::DRAWS),
    ]);
    if let Some(model) = &how.model {
        args.push(format!("--model={model}"));
    }
    if let Some(effort) = how.effort {
        args.push(format!("--effort={}", effort_name(effort)));
    }
    if let Some(session) = &how.resume {
        args.extend(["--resume".into(), session.clone()]);
        if how.fork {
            args.push("--fork-session".into());
            if let Some(at) = &how.at {
                args.extend(["--resume-session-at".into(), at.clone()]);
            }
        }
    }
    let own = [
        ("DISABLE_AUTOUPDATER", "1"),
        ("CLAUDE_CODE_ENTRYPOINT", NAME),
        ("CLAUDE_CODE_STARTUP_FAILURE_RESULTS", "1"),
        ("CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD", "1"),
    ];
    let env: Vec<(&str, &str)> = ENV.into_iter().chain(own).collect();
    let line = there::starts(there, &env, "claude", &args)?;
    let there::Line {
        child,
        job,
        mut stdin,
        out: stdout,
        errors,
        home,
    } = there::open(there, AGENT, line).await?;

    // Writing apart from reading: otherwise both sides can wait for each other with full pipes.
    let (to, mut lines) = unbounded_channel::<Value>();
    tokio::spawn(async move {
        while let Some(line) = lines.recv().await {
            let line = format!("{line}\n");
            if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                return;
            }
        }
    });
    let (tx, rx) = unbounded_channel();
    let (out, out_rx) = unbounded_channel();
    let number = child.id().unwrap_or(0);
    let plans = PathBuf::from(format!("{home}/.claude/plans"));
    how.cwd = PathBuf::from(&there.folder);
    let mut chat = Chat::new(out, to, &how, plans, Some((job, number)));
    chat.there = Some(there.folder.clone());
    tokio::spawn(run(chat, rx, stdout.lines(), child, errors));
    let rx = there::pass_on(out_rx, there.name.clone(), AGENT);
    Ok(Session { tx, rx })
}

/// A file of the user in a message to the other computer. It can't open anything here.
pub(crate) fn attached(file: &Path) -> Vec<Value> {
    let words = |t: String| json!({ "type": "text", "text": t });
    if let Some(picture) = picture_block(file) {
        let name = there::named(file);
        return vec![
            words(format!("The user added the picture {name}:")),
            picture,
        ];
    }
    vec![words(
        there::as_words(file).unwrap_or_else(|| there::stays(file)),
    )]
}
