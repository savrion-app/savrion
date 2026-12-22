//! Signing in with an agent's own program: `claude auth login` and `codex login`. Each opens the user's browser, where the
//! user signs in with the maker of the agent, and keeps the sign-in itself. We start it without a window and wait until
//! it ends. Its page is shown too, for when no browser opened, and a code from that page goes straight to the program.
//! Nothing of this is written down, and we never see the password, the key or the files it makes.

use crate::job::command_apart;
use protocol::{AgentKind, Problem, ProblemKind};
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// What the program waits for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Waits {
    /// The page, when it said which one.
    pub url: Option<String>,
    /// It also takes a code that the page shows.
    pub code: bool,
    pub wrong: bool,
}

/// Ends when the program says it's done. `stop`: the user doesn't want it anymore.
pub async fn sign_in(
    kind: AgentKind,
    env: &[(String, String)],
    stop: &Notify,
    codes: UnboundedReceiver<String>,
    heard: impl FnMut(Waits) + Send,
) -> Result<(), Problem> {
    if kind.is_acp() {
        let words = format!(
            "Sign in with the own program of {}. Savrion can't do that for you yet.",
            crate::name(kind)
        );
        return Err(no(ProblemKind::Other, &words));
    }
    crate::ready().await;
    let find = tokio::task::spawn_blocking(move || crate::installed::find(kind)).await;
    let Some(exe) = find.ok().flatten() else {
        return Err(no(
            ProblemKind::AgentMissing,
            "Install it first, then sign in.",
        ));
    };
    let args: &[&str] = match kind {
        AgentKind::Claude => &["auth", "login"],
        _ => &["login"],
    };
    wait(&exe, args, env, stop, codes, heard).await
}

fn no(kind: ProblemKind, text: &str) -> Problem {
    Problem {
        kind,
        text: text.into(),
        detail: None,
    }
}

async fn wait(
    exe: &Path,
    args: &[&str],
    env: &[(String, String)],
    stop: &Notify,
    mut codes: UnboundedReceiver<String>,
    mut heard: impl FnMut(Waits) + Send,
) -> Result<(), Problem> {
    let mut c = command_apart(exe);
    crate::accounts::give(&mut c, env);
    c.args(args)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Not in a job that ends everything it started, and without the mark for the next engine: the browser can be one of
    // those.
    let mut child = c.spawn().map_err(|e| Problem {
        detail: Some(e.to_string()),
        ..no(ProblemKind::Other, "The sign-in couldn't start.")
    })?;
    let mut stdin = child.stdin.take();
    let (tx, mut said) = unbounded_channel();
    listen(child.stdout.take(), tx.clone());
    listen(child.stderr.take(), tx);
    let (mut text, mut last) = (String::new(), Waits::default());
    let ended = loop {
        tokio::select! {
            ended = child.wait() => break Some(ended),
            _ = stop.notified() => break None,
            Some(more) = said.recv() => {
                text.push_str(&more);
                let now = waits(&text, &last);
                // Only the end can still become something.
                if text.len() > 32 << 10 {
                    text = text.chars().rev().take(4096).collect::<Vec<_>>().into_iter().rev().collect();
                }
                if now != last {
                    last = now.clone();
                    heard(now);
                }
            }
            Some(code) = codes.recv() => {
                // One line, so it can only ever be one answer.
                let code: String = code.chars().filter(|c| !c.is_control()).collect();
                if let Some(to) = &mut stdin {
                    let _ = to.write_all(format!("{}\n", code.trim()).as_bytes()).await;
                    let _ = to.flush().await;
                }
                text.clear();
                last.wrong = false;
            }
        }
    };
    match ended {
        Some(Ok(s)) if s.success() => Ok(()),
        // What it said stays out of this: it can hold an address with a key in it.
        Some(_) => Err(no(
            ProblemKind::SignedOut,
            "The sign-in didn't finish. Try it again.",
        )),
        None => {
            let _ = child.kill().await;
            Err(no(ProblemKind::SignedOut, "You stopped the sign-in."))
        }
    }
}

fn listen(from: Option<impl AsyncRead + Unpin + Send + 'static>, to: UnboundedSender<String>) {
    let Some(mut from) = from else { return };
    tokio::spawn(async move {
        let mut buffer = [0; 4096];
        while let Ok(n) = from.read(&mut buffer).await {
            if n == 0 {
                break;
            }
            let _ = to.send(String::from_utf8_lossy(&buffer[..n]).into_owned());
        }
    });
}

/// Reads the page and the question for a code from what it said. An address counts once something stands behind it, so
/// never half of one.
fn waits(text: &str, before: &Waits) -> Waits {
    let mut rest = text;
    let mut url = before.url.clone();
    while let Some(i) = rest.find("https://") {
        let from = &rest[i..];
        // In a terminal it can be a link, and then signs that can't be seen stand around it.
        let Some(end) = from.find(|c: char| c.is_whitespace() || c.is_control()) else {
            break;
        };
        url = Some(from[..end].into());
        rest = &from[end..];
    }
    let low = text.to_lowercase();
    Waits {
        url,
        code: before.code || low.contains("paste code") || low.contains("enter the code"),
        wrong: before.wrong || low.contains("invalid code"),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// cmd plays the program. No real one, so no browser opens.
    async fn plays(
        lines: &str,
        stop: &Notify,
        codes: UnboundedReceiver<String>,
        heard: impl FnMut(Waits) + Send,
    ) -> Result<(), Problem> {
        let top = tempfile::tempdir().unwrap();
        let file = top.path().join("login.cmd");
        std::fs::write(&file, format!("@echo off\r\n{lines}")).unwrap();
        let cmd = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
        let args = ["/d", "/c", file.to_str().unwrap()];
        wait(&cmd, &args, &[], stop, codes, heard).await
    }
    fn none() -> UnboundedReceiver<String> {
        unbounded_channel().1
    }

    #[tokio::test]
    async fn the_end_of_the_program_is_the_end_of_the_sign_in() {
        let stop = Notify::new();
        assert_eq!(plays("echo fine", &stop, none(), |_| ()).await, Ok(()));
        let failed = plays("echo https://x/?key=1\r\nexit 1", &stop, none(), |_| ()).await;
        let failed = failed.unwrap_err();
        assert_eq!(failed.kind, ProblemKind::SignedOut);
        assert_eq!(failed.detail, None, "what it said stays there");
    }

    #[tokio::test]
    async fn stop_ends_it() {
        let (stop, began) = (Notify::new(), Instant::now());
        let later = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            stop.notify_one();
        };
        let (got, ()) = tokio::join!(plays("set /p x=", &stop, none(), |_| ()), later);
        assert!(got.unwrap_err().text.contains("stopped"));
        assert!(began.elapsed() < Duration::from_secs(10));
    }

    /// As Claude says it: the page, a question for a code, and that a code is wrong. Then the right one.
    #[tokio::test]
    async fn the_page_and_a_code() {
        let stop = Notify::new();
        let (code, codes) = unbounded_channel();
        let seen = Mutex::new(vec![]);
        let heard = |w: Waits| {
            let mut seen = seen.lock().unwrap();
            if w.wrong {
                code.send(" a&b#right\r\n".to_string()).unwrap();
            } else if w.code && seen.iter().all(|s: &Waits| !s.code) {
                code.send("nope".to_string()).unwrap();
            }
            seen.push(w);
        };
        let lines = "echo If the browser didn't open, visit: https://claude.test/a?b=1\r\n\
            :again\r\nset x=\r\nset /p x=Paste code here if prompted ^> \r\n\
            if \"%x%\"==\"a&b#right\" exit 0\r\necho Invalid code. 1>&2\r\ngoto again\r\n";
        let got = plays(lines, &stop, codes, heard).await;
        assert_eq!(got, Ok(()));
        let seen = seen.into_inner().unwrap();
        let url = Some("https://claude.test/a?b=1".to_string());
        assert!(seen.iter().any(|w| w.url == url && w.code && !w.wrong));
        assert!(seen.iter().any(|w| w.wrong));
    }

    #[test]
    fn an_address_is_whole_or_not_there() {
        let read = |t: &str| waits(t, &Waits::default()).url;
        assert_eq!(read("visit: https://a.test/x?sta"), None);
        assert_eq!(
            read("visit: https://a.test/x?state=1\n").as_deref(),
            Some("https://a.test/x?state=1")
        );
        let link = "visit: \u{1b}]8;;https://a.test/x\u{7}https://a.test/x\u{1b}]8;;\u{7}.";
        assert_eq!(read(link).as_deref(), Some("https://a.test/x"));
        assert_eq!(read("server on http://localhost:1455 \n"), None);
    }
}
