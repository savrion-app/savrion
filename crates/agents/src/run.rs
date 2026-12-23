//! Runs one of the user's own checks in the copy of a task: hidden, with Git's programs switched off, with Stop and a
//! time limit that end everything it started, and with only the end of a long output kept.

use crate::job::{self, Job};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::sync::Notify;
use tokio::time::{sleep, sleep_until};

/// The most output that is kept: the end of it, where tests say how it went.
pub const KEPT: usize = 1 << 20;
/// The most output that is passed on while it runs.
const HEARD: usize = 256 << 10;

#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    /// By `stop`.
    Stopped,
    /// After the time limit.
    TooLong,
    /// It couldn't start. The raw words of the system.
    NotStarted(String),
}

#[derive(Debug)]
pub struct Ran {
    /// The exit code, when it ended by itself.
    pub code: Option<i32>,
    pub output: String,
    pub ms: u64,
    /// None: it ended by itself.
    pub ended: Option<Ended>,
}

/// Runs `line` as the user wrote it, in `cwd`. `heard` gets the output while it comes.
pub async fn check(
    cwd: &Path,
    line: &str,
    limit: Duration,
    stop: &Notify,
    heard: impl FnMut(&str),
) -> Ran {
    run(cwd, line, limit, &[], false, stop, heard).await
}

/// Like `check`, without an end of its own and with these names in its environment. `quiet`: everything else on this
/// computer goes first.
pub async fn step(
    cwd: &Path,
    line: &str,
    env: &[(&str, &str)],
    quiet: bool,
    stop: &Notify,
    heard: impl FnMut(&str),
) -> Ran {
    run(cwd, line, Duration::MAX, env, quiet, stop, heard).await
}

async fn run(
    cwd: &Path,
    line: &str,
    limit: Duration,
    env: &[(&str, &str)],
    quiet: bool,
    stop: &Notify,
    mut heard: impl FnMut(&str),
) -> Ran {
    let began = Instant::now();
    let ms = |b: Instant| b.elapsed().as_millis() as u64;
    crate::ready().await;
    let mut c = job::shell(line);
    if quiet {
        job::after_others(&mut c);
    }
    c.envs(env.iter().copied());
    c.current_dir(cwd)
        .envs(job::git_guard(cwd, false).await)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let not_started = |e: String| Ran {
        code: None,
        output: String::new(),
        ms: ms(began),
        ended: Some(Ended::NotStarted(e)),
    };
    let mut child = match c.spawn() {
        Ok(child) => child,
        Err(e) => return not_started(crate::or_too_long(&e.to_string(), cwd)),
    };
    let tree = match Job::new(&child).map(|j| j.runs_for(cwd)) {
        Ok(tree) => tree,
        Err(e) => {
            // Without it, Stop couldn't end what the check starts, so it doesn't run.
            let _ = child.start_kill();
            let _ = child.wait().await;
            return not_started(e.to_string());
        }
    };
    let (Some(mut out), Some(mut err)) = (child.stdout.take(), child.stderr.take()) else {
        tree.end();
        return not_started("no output".into());
    };
    let (mut kept, mut left_out, mut passed) = (Vec::new(), 0usize, 0usize);
    let mut keep = |bytes: &[u8], kept: &mut Vec<u8>| {
        kept.extend_from_slice(bytes);
        if kept.len() > 2 * KEPT {
            let cut = kept.len() - KEPT;
            left_out += cut;
            kept.drain(..cut);
        }
    };
    let mut pass = |bytes: &[u8]| {
        if passed < HEARD {
            passed += bytes.len();
            heard(&String::from_utf8_lossy(bytes));
        }
    };
    let (mut a, mut b) = ([0u8; 8192], [0u8; 8192]);
    let (mut out_open, mut err_open) = (true, true);
    let deadline = sleep(limit);
    tokio::pin!(deadline);
    let mut exited: Option<Option<i32>> = None;
    // After it ended, what it left running has a moment to let go of the output. Then it's ended too.
    let mut grace: Option<tokio::time::Instant> = None;
    let mut ended = None;
    loop {
        if exited.is_some() && !out_open && !err_open {
            break;
        }
        tokio::select! {
            n = out.read(&mut a), if out_open => match n {
                Ok(n) if n > 0 => { keep(&a[..n], &mut kept); pass(&a[..n]) }
                _ => out_open = false,
            },
            n = err.read(&mut b), if err_open => match n {
                Ok(n) if n > 0 => { keep(&b[..n], &mut kept); pass(&b[..n]) }
                _ => err_open = false,
            },
            s = child.wait(), if exited.is_none() => {
                exited = Some(s.ok().and_then(|s| s.code()));
                grace = Some(tokio::time::Instant::now() + Duration::from_millis(500));
            }
            _ = sleep_until(grace.unwrap_or_else(tokio::time::Instant::now)), if grace.is_some() => break,
            _ = &mut deadline, if exited.is_none() => { ended = Some(Ended::TooLong); break }
            _ = stop.notified(), if exited.is_none() => { ended = Some(Ended::Stopped); break }
        }
    }
    // Everything it started ends with it, also a server it left running.
    tree.end();
    let code = match exited {
        Some(code) => code,
        None => {
            let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
            None
        }
    };
    if kept.len() > KEPT {
        let cut = kept.len() - KEPT;
        left_out += cut;
        kept.drain(..cut);
    }
    let mut output = String::from_utf8_lossy(&kept).into_owned();
    if left_out > 0 {
        output = format!(
            "(Savrion kept only the last {} MB of this output. {} MB before it were left out.)\n{output}",
            KEPT >> 20,
            left_out.div_ceil(1 << 20)
        );
    }
    Ran {
        code,
        output,
        ms: ms(began),
        ended,
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    async fn run(dir: &Path, line: &str, limit: u64, stop: &Notify) -> (Ran, String) {
        let mut heard = String::new();
        let ran = check(dir, line, Duration::from_secs(limit), stop, |t| heard += t).await;
        (ran, heard)
    }

    #[tokio::test]
    async fn a_check_ends_by_itself_by_stop_or_by_its_time() {
        let dir = tempfile::tempdir().unwrap();
        let stop = Notify::new();
        let (ran, heard) = run(
            dir.path(),
            "echo checked a & echo to err 1>&2 & exit /b 3",
            30,
            &stop,
        )
        .await;
        assert_eq!((ran.code, ran.ended.clone()), (Some(3), None), "{ran:?}");
        assert!(
            ran.output.contains("checked a") && ran.output.contains("to err"),
            "{ran:?}"
        );
        assert!(heard.contains("checked a"));

        // Too long: ended with what it started.
        let began = Instant::now();
        let (ran, _) = run(dir.path(), "ping -n 30 127.0.0.1 >nul", 1, &stop).await;
        assert_eq!((ran.code, ran.ended), (None, Some(Ended::TooLong)));
        assert!(began.elapsed() < Duration::from_secs(10));

        // Stop.
        stop.notify_one();
        let (ran, _) = run(dir.path(), "ping -n 30 127.0.0.1 >nul", 60, &stop).await;
        assert_eq!(ran.ended, Some(Ended::Stopped));

        // What it leaves running is ended, and doesn't keep it waiting.
        let began = Instant::now();
        let (ran, _) = run(
            dir.path(),
            "start /b ping -n 30 127.0.0.1 & echo left",
            60,
            &stop,
        )
        .await;
        assert_eq!((ran.code, ran.ended), (Some(0), None));
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{:?}",
            began.elapsed()
        );
    }

    /// The copy is the agent's. A program it put there under a known name doesn't run in place of the real one.
    #[tokio::test]
    async fn a_program_in_the_copy_does_not_take_a_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("hostname.cmd"), "@echo planted\r\n").unwrap();
        std::fs::write(dir.path().join("hostname.bat"), "@echo planted\r\n").unwrap();
        let (ran, _) = run(dir.path(), "hostname", 30, &Notify::new()).await;
        assert!(!ran.output.contains("planted"), "{ran:?}");
        assert_eq!(ran.code, Some(0), "{ran:?}");
    }

    #[tokio::test]
    async fn only_the_end_of_a_long_output_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let line = "a".repeat(1000);
        std::fs::write(
            dir.path().join("big.txt"),
            format!("{line}\r\n").repeat(3000) + "THE END\r\n",
        )
        .unwrap();
        let (ran, heard) = run(dir.path(), "type big.txt", 30, &Notify::new()).await;
        assert!(
            ran.output.len() <= KEPT + 200 && ran.output.len() >= KEPT,
            "{}",
            ran.output.len()
        );
        assert!(
            ran.output.starts_with("(Savrion kept only the last 1 MB")
                && ran.output.trim_end().ends_with("THE END")
        );
        assert!(heard.len() < 2 * HEARD);
    }
}
