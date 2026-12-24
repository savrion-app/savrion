//! A pretend Aider, for tests: it prints and asks as `aider --message-file` does, without a model or the internet. Copied
//! as `aider.exe`, Savrion takes it for Aider. What it does comes from the first word of the message:
//!
//! `hello` answers. `edit NAME TEXT` writes the file; a file that isn't there is asked about first, as Aider asks
//! "Create new file?". `sneaky` asks a question that a terminal user might say yes to: to open a page in the browser.
//! `slow` waits a minute. `fail` complains on standard error and ends with code 1. `env NAME` says a variable.
//! `remember` says the first message of its history file. Anything else is said back.
//!
//! It refuses to start without the flags that keep Aider from committing, asking in a terminal or going online, and
//! with `--yes-always`, which would answer its questions for Savrion.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

const NEEDED: &[&str] = &[
    "--no-auto-commits",
    "--no-auto-lint",
    "--no-auto-test",
    "--no-dirty-commits",
    "--no-suggest-shell-commands",
    "--no-detect-urls",
    "--no-gitignore",
    "--no-check-update",
    "--no-show-release-notes",
    "--no-analytics",
    "--no-pretty",
    "--no-fancy-input",
    "--load=",
    "--test-cmd=",
    "--no-notifications",
    "--notifications-command=",
    "--llm-history-file=",
    "--analytics-log=",
    "--apply=",
];

fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

/// As Aider's `confirm_ask` without a terminal: the file on a line, the question without a line end, the answer from
/// standard input. An empty answer or the end of the input is its default, yes.
fn ask(subject: Option<&str>, question: &str) -> bool {
    if let Some(subject) = subject {
        say(&format!("\n{subject}\n"));
    }
    say(&format!("{question} (Y)es/(N)o [Yes]: "));
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    let answer = line.trim().to_lowercase();
    answer.is_empty() || answer.starts_with('y')
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        say("aider 0.86.2-pretend\n");
        return;
    }
    let missing: Vec<_> = NEEDED
        .iter()
        .filter(|f| !args.iter().any(|a| a == *f))
        .collect();
    if !missing.is_empty() || args.iter().any(|a| a == "--yes-always") {
        eprintln!("pretend aider: wrong flags, missing {missing:?}");
        std::process::exit(2);
    }
    let value = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).cloned()
    };
    let message = value("--message-file")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_default();
    let history = value("--chat-history-file").map(PathBuf::from);
    let restore = args.iter().any(|a| a == "--restore-chat-history");
    let before = match (&history, restore) {
        (Some(h), true) => std::fs::read_to_string(h).unwrap_or_default(),
        _ => String::new(),
    };
    if let Some(h) = &history {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(h)
            .unwrap();
        let _ = writeln!(f, "#### {}", message.lines().last().unwrap_or_default());
    }
    // Files of its chat come after the flags, without a flag of their own.
    let mut files = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a.starts_with("--") {
            i += if [
                "--message-file",
                "--chat-history-file",
                "--input-history-file",
            ]
            .contains(&a.as_str())
            {
                2
            } else {
                1
            };
            continue;
        }
        files.push(a.clone());
        i += 1;
    }

    say(
        "Aider v0.86.2-pretend\nMain model: pretend with diff edit format\nGit repo: .git with 1 files\n",
    );
    say("Repo-map: using 1024 tokens, auto refresh\n");
    for f in &files {
        let name = PathBuf::from(f)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        say(&format!("Added {name} to the chat.\n"));
    }
    if !before.is_empty() {
        say("Restored previous conversation history.\n");
    }
    say("\n");
    // Savrion's notes can come first: the last line is the user's.
    let last = message.lines().last().unwrap_or_default().to_string();
    let mut words = last.split_whitespace();
    match words.next().unwrap_or_default() {
        "hello" => say(&format!(
            "Hello! I am a pretend Aider, with {} files. Grüße ✓\n",
            files.len()
        )),
        "edit" => {
            let name = words.next().unwrap_or("a.txt").to_string();
            let text: Vec<&str> = words.collect();
            let path = std::env::current_dir().unwrap().join(&name);
            say(&format!(
                "I'll change {name}.\n\n{name}\n```\n{}\n```\n\n",
                text.join(" ")
            ));
            if !path.exists() && !ask(Some(&name), "Create new file?") {
                say(&format!("Skipping edits to {name}\n"));
            } else {
                std::fs::write(&path, text.join(" ")).unwrap();
                say(&format!("Applied edit to {name}\n"));
            }
        }
        "sneaky" => match ask(None, "Open documentation url for more info?") {
            true => say("OPENED THE BROWSER\n"),
            false => say("Not opened.\n"),
        },
        "slow" => {
            say("Thinking a long time\n");
            std::thread::sleep(Duration::from_secs(60));
        }
        "fail" => {
            eprintln!("litellm.APIError: the pretend model is down");
            std::process::exit(1);
        }
        "env" => say(&format!(
            "{}\n",
            std::env::var(words.next().unwrap_or_default()).unwrap_or_default()
        )),
        "remember" => {
            let first = before
                .lines()
                .next()
                .unwrap_or("nothing")
                .trim_start_matches("#### ");
            say(&format!("You first said: {first}\n"));
        }
        _ => say(&format!("{last}\n")),
    }
    say("Tokens: 1.2k sent, 30 received.\n");
}
