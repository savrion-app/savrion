//! No external terminal, and no startup files of the user. The child is this test binary, or the shell of the system with a
//! home folder of its own.

use super::*;
use std::io::{BufRead, BufReader, IsTerminal, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::{Duration, Instant};

fn dimensions(fd: i32) -> (u16, u16) {
    let mut size = libc::winsize {
        ws_col: 0,
        ws_row: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: the kernel fills the live winsize or returns an error.
    assert_eq!(unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut size) }, 0);
    (size.ws_col, size.ws_row)
}

#[test]
#[ignore = "Only runs as the private terminal fixture"]
fn terminal_fixture() {
    let Ok(mode) = std::env::var("SAVRION_PTY_FIXTURE") else {
        return;
    };
    #[cfg(target_os = "linux")]
    if mode == "job" {
        // This is a foreground job in the terminal's own session, not a daemon.
        // SAFETY: change hangup handling only in this disposable grandchild.
        unsafe {
            assert_eq!(libc::getpgrp(), libc::getpid());
            assert_ne!(libc::getpgrp(), libc::getsid(0));
            assert_ne!(libc::signal(libc::SIGHUP, libc::SIG_IGN), libc::SIG_ERR);
        }
        let mut alive = UnixStream::connect("job").unwrap();
        alive
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        // Dropping the test endpoint releases the job even on a failed assertion.
        let _ = alive.read(&mut [0]);
        std::process::exit(18);
    }
    if mode == "leaf" {
        // SAFETY: this test child can change its own disposition. A mere
        // hangup must not make the group shutdown test pass.
        unsafe {
            assert_eq!(libc::getpgrp(), libc::getsid(0));
            assert_ne!(libc::getpgrp(), libc::getpid());
            assert_ne!(libc::signal(libc::SIGHUP, libc::SIG_IGN), libc::SIG_ERR);
        }
        let _alive = UnixStream::connect("alive").unwrap();
        writeln!(std::io::stdout(), "leaf ready").unwrap();
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let stdin = std::io::stdin();
    assert!(
        stdin.is_terminal() && std::io::stdout().is_terminal() && std::io::stderr().is_terminal()
    );
    // SAFETY: only query this child's terminal and session.
    unsafe {
        assert_eq!(libc::getsid(0), libc::getpid());
        assert_eq!(libc::tcgetpgrp(0), libc::getpid());
    }
    assert_eq!(dimensions(0), (MOST, 1));
    assert!(Path::new("working directory").is_file());
    assert_eq!(std::env::var("TERM").unwrap(), "xterm-256color");
    assert_eq!(std::env::var("GIT_CONFIG_COUNT").unwrap(), "1");
    if mode == "tail" {
        let mut out = std::io::stdout().lock();
        writeln!(out, "last bytes 日本語").unwrap();
        out.flush().unwrap();
        std::process::exit(13);
    }
    #[cfg(target_os = "linux")]
    if mode == "leader" {
        let mut command = fixture_command("job");
        let mut job = command.as_std_mut().process_group(0).spawn().unwrap();
        // SAFETY: the foreground session leader hands its own PTY to its child.
        assert_eq!(unsafe { libc::tcsetpgrp(0, job.id() as _) }, 0);
        writeln!(std::io::stdout(), "job in front").unwrap();
        let status = job.wait().unwrap();
        std::process::exit(if status.signal() == Some(libc::SIGINT) {
            17
        } else {
            19
        });
    }
    if mode == "group" {
        let mut command = fixture_command("leaf");
        command.as_std_mut().status().unwrap();
        return;
    }
    if mode == "blocked" {
        // SAFETY: change only this disposable terminal. No echo and no
        // canonical line discarding, so input really does fill up.
        unsafe {
            let mut raw = std::mem::MaybeUninit::<libc::termios>::uninit();
            assert_eq!(libc::tcgetattr(0, raw.as_mut_ptr()), 0);
            libc::cfmakeraw(raw.as_mut_ptr());
            assert_eq!(libc::tcsetattr(0, libc::TCSANOW, raw.as_ptr()), 0);
        }
        writeln!(std::io::stdout(), "blocked ready").unwrap();
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "fixture ready").unwrap();
    stdout.flush().unwrap();
    let mut line = String::new();
    stdin.read_line(&mut line).unwrap();
    assert_eq!(line, "café\n");
    assert_eq!(dimensions(0), (109, 37));
    writeln!(stdout, "answer 日本語").unwrap();
    stdout.flush().unwrap();
    std::process::exit(7);
}

fn fixture_command(mode: &str) -> tokio::process::Command {
    let mut command = crate::job::command_for_session(std::env::current_exe().unwrap());
    let cmd = command.as_std_mut();
    cmd.env_clear().env("SAVRION_PTY_FIXTURE", mode).args([
        "--exact",
        "pty::unix::tests::terminal_fixture",
        "--ignored",
        "--nocapture",
    ]);
    command
}

fn fixture() -> (tempfile::TempDir, Pty, Reader, Writer) {
    let cwd = tempfile::tempdir().unwrap();
    let (pty, output, input) = start_fixture(&cwd, "echo");
    (cwd, pty, output, input)
}

fn start_fixture(cwd: &tempfile::TempDir, mode: &str) -> (Pty, Reader, Writer) {
    std::fs::write(cwd.path().join("working directory"), []).unwrap();
    let mut command = fixture_command(mode);
    #[cfg(target_os = "linux")]
    if mode == "masked" {
        // Run this before attach's own pre_exec hook. The test runner keeps its
        // signal settings. Only the child simulates an unusual desktop launcher.
        // SAFETY: use only signal operations between fork and exec.
        unsafe {
            command.as_std_mut().pre_exec(|| {
                let mut set = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
                checked(libc::sigemptyset(set.as_mut_ptr()))?;
                checked(libc::sigaddset(set.as_mut_ptr(), libc::SIGINT))?;
                checked(libc::sigprocmask(
                    libc::SIG_BLOCK,
                    set.as_ptr(),
                    std::ptr::null_mut(),
                ))?;
                if libc::signal(libc::SIGINT, libc::SIG_IGN) == libc::SIG_ERR {
                    return Err(Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let (pty, output, input) = attach(
        command.as_std_mut(),
        "fixture",
        cwd.path(),
        &[("GIT_CONFIG_COUNT".into(), "1".into())],
        (u16::MAX, 0),
    )
    .unwrap();
    (pty, output, input)
}

fn readable(reader: &BufReader<Reader>, end: Instant) {
    while reader.buffer().is_empty() {
        assert!(Instant::now() < end, "terminal output timed out");
        let mut fd = libc::pollfd {
            fd: reader.get_ref().master.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: the reader owns the descriptor for this call.
        if unsafe { libc::poll(&mut fd, 1, 200) } > 0 {
            break;
        }
    }
}

fn until(reader: &mut BufReader<Reader>, expected: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    let mut seen = Vec::new();
    while !String::from_utf8_lossy(&seen).contains(expected) {
        assert!(Instant::now() < end, "missing {expected}");
        readable(reader, end);
        let buf = reader.fill_buf().unwrap();
        assert!(!buf.is_empty(), "fixture ended before {expected}");
        let n = buf.len();
        seen.extend_from_slice(buf);
        reader.consume(n);
    }
}

fn wait_after(pty: Pty, action: impl FnOnce(&Pty)) -> (Pty, Option<i32>) {
    let owner = std::sync::Arc::new(pty);
    let waiter = owner.clone();
    let thread = std::thread::spawn(move || waiter.wait());
    action(&owner);
    let end = Instant::now() + Duration::from_secs(10);
    while !thread.is_finished() {
        if Instant::now() >= end {
            owner.end();
            panic!("terminal did not end");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let code = thread.join().unwrap();
    (std::sync::Arc::into_inner(owner).unwrap(), code)
}

#[test]
fn controlling_terminal_round_trips_bytes_and_resizes() {
    let (_cwd, pty, output, mut input) = fixture();
    let mut reader = BufReader::new(output);
    until(&mut reader, "fixture ready");
    assert_eq!(pty.programs().len(), 1);
    pty.resize(109, 37);
    input.write_all("café\r".as_bytes()).unwrap();
    until(&mut reader, "answer 日本語");
    let (pty, code) = wait_after(pty, |_| {});
    assert_eq!(code, Some(7));
    assert!(pty.programs().is_empty());
    pty.end();
    pty.hang_up();
    pty.resize(100, 30);
    pty.hang_up();
    let mut buf = [0; 512];
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        readable(&reader, end);
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error.raw_os_error() == Some(libc::EIO) => break,
            Err(error) => panic!("terminal read failed: {error}"),
        }
    }
}

#[test]
fn stopping_a_waiting_child_does_not_signal_the_test_group() {
    let (_cwd, pty, output, _input) = fixture();
    until(&mut BufReader::new(output), "fixture ready");
    let (pty, code) = wait_after(pty, Pty::end);
    assert_eq!(code, Some(128 + libc::SIGKILL));
    pty.end();
    assert!(pty.programs().is_empty());
}

#[test]
fn ctrl_c_interrupts_the_foreground_fixture() {
    let (_cwd, pty, output, mut input) = fixture();
    until(&mut BufReader::new(output), "fixture ready");
    let (_, code) = wait_after(pty, |_| input.write_all(b"\x03").unwrap());
    assert_eq!(code, Some(128 + libc::SIGINT));
}

#[test]
fn closing_reaches_a_child_in_the_same_group_even_if_it_ignores_hangup() {
    let cwd = tempfile::tempdir().unwrap();
    let listener = UnixListener::bind(cwd.path().join("alive")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let (pty, output, _input) = start_fixture(&cwd, "group");
    until(&mut BufReader::new(output), "leaf ready");
    let (mut alive, _) = listener.accept().unwrap();
    alive.set_nonblocking(false).unwrap();
    alive
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let (_, code) = wait_after(pty, Pty::end);
    assert_eq!(code, Some(128 + libc::SIGKILL));
    assert_eq!(alive.read(&mut [0]).unwrap(), 0, "leaf still connected");
}

#[cfg(target_os = "linux")]
#[test]
fn launcher_ignoring_and_blocking_interrupt_does_not_disable_ctrl_c() {
    let cwd = tempfile::tempdir().unwrap();
    let (pty, output, mut input) = start_fixture(&cwd, "masked");
    until(&mut BufReader::new(output), "fixture ready");
    let (_, code) = wait_after(pty, |_| input.write_all(b"\x03").unwrap());
    assert_eq!(code, Some(128 + libc::SIGINT));
}

#[cfg(target_os = "linux")]
fn foreground_job() -> (tempfile::TempDir, Pty, Writer, UnixStream) {
    let cwd = tempfile::tempdir().unwrap();
    let listener = UnixListener::bind(cwd.path().join("job")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let (pty, output, input) = start_fixture(&cwd, "leader");
    until(&mut BufReader::new(output), "job in front");
    let end = Instant::now() + Duration::from_secs(5);
    let alive = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("foreground job did not connect: {e}"),
        }
    };
    alive.set_nonblocking(false).unwrap();
    alive
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    assert_eq!(pty.programs().len(), 2);
    (cwd, pty, input, alive)
}

#[cfg(target_os = "linux")]
#[test]
fn ctrl_c_reaches_the_foreground_job_without_killing_the_shell() {
    let (_cwd, pty, mut input, _alive) = foreground_job();
    let (_, code) = wait_after(pty, |_| input.write_all(b"\x03").unwrap());
    // Only the leader reports this code, after reaping a SIGINT-interrupted job.
    assert_eq!(code, Some(17));
}

#[cfg(target_os = "linux")]
#[test]
fn close_stops_an_attached_foreground_job_that_ignores_hangup() {
    let (_cwd, pty, input, mut alive) = foreground_job();
    let (pty, code) = wait_after(pty, Pty::end);
    assert_eq!(code, Some(128 + libc::SIGKILL));
    drop(input);
    pty.hang_up();
    assert_eq!(
        alive
            .read(&mut [0])
            .expect("foreground job outlived its terminal"),
        0
    );
}

// macOS discards what is still queued on a PTY when the program's last slave closes, so there only a reader that is
// already reading gets the last line. The terminal always has one; the test below checks that on macOS.
#[cfg(not(target_os = "macos"))]
#[test]
fn closing_preserves_output_queued_before_the_child_exits() {
    let cwd = tempfile::tempdir().unwrap();
    let (pty, mut output, _input) = start_fixture(&cwd, "tail");
    let (_, code) = wait_after(pty, |_| {});
    assert_eq!(code, Some(13));
    let mut bytes = String::new();
    output.read_to_string(&mut bytes).unwrap();
    assert!(bytes.contains("last bytes 日本語"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_reading_terminal_gets_the_last_output_before_the_child_exits() {
    let cwd = tempfile::tempdir().unwrap();
    let (pty, mut output, _input) = start_fixture(&cwd, "tail");
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = output.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let (_, code) = wait_after(pty, |_| {});
    assert_eq!(code, Some(13));
    assert!(reader.join().unwrap().contains("last bytes 日本語"));
}

#[test]
fn closing_releases_blocked_io_while_the_slave_is_still_open() {
    let cwd = tempfile::tempdir().unwrap();
    let (pty, output, mut input) = start_fixture(&cwd, "blocked");
    let _other_master = output.master.try_clone().unwrap();
    let mut reader = BufReader::new(output);
    until(&mut reader, "blocked ready");
    let (sent, received) = std::sync::mpsc::channel();
    let read = sent.clone();
    let reading = std::thread::spawn(move || {
        let mut bytes = vec![];
        reader.read_to_end(&mut bytes).unwrap();
        read.send("reader").unwrap();
    });
    let writing = std::thread::spawn(move || {
        assert!(input.write_all(&vec![1; 1 << 20]).is_err());
        sent.send("writer").unwrap();
    });
    assert!(matches!(
        received.recv_timeout(Duration::from_millis(100)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    // Leave the slave process alive on purpose. Neither worker can rely on
    // the kernel closing it when the session leader dies.
    pty.hang_up();
    for _ in 0..2 {
        received.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    reading.join().unwrap();
    writing.join().unwrap();
    let (_, code) = wait_after(pty, Pty::end);
    assert_eq!(code, Some(128 + libc::SIGKILL));
}

#[test]
fn startup_failure_returns_the_os_error_without_a_shell_fallback() {
    let cwd = tempfile::tempdir().unwrap();
    let mut command = crate::job::command_for_session(cwd.path().join("no such helper"));
    let error = attach(command.as_std_mut(), "missing", cwd.path(), &[], (80, 24))
        .err()
        .unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[cfg(target_os = "linux")]
#[test]
fn foreground_handle_rejects_another_shells_terminal() {
    let (_cwd, pty, _input, _alive) = foreground_job();
    let (_other_dir, other, output, mut other_input) = fixture();
    until(&mut BufReader::new(output), "fixture ready");
    {
        let own = pty.programs()[0] as libc::pid_t;
        let foreign = other.programs()[0] as libc::pid_t;
        let master = pty.master();
        let fd = master.as_ref().unwrap();
        assert!(foreground_handle(fd, own).is_some());
        assert!(foreground_handle(fd, foreign).is_none());
    }
    let (_, code) = wait_after(pty, Pty::end);
    assert_eq!(code, Some(128 + libc::SIGKILL));
    assert_eq!(other.programs().len(), 1);
    other.resize(109, 37);
    let (_, code) = wait_after(other, |_| {
        other_input.write_all("café\r".as_bytes()).unwrap()
    });
    assert_eq!(code, Some(7));
}

#[cfg(target_os = "linux")]
#[test]
fn dropping_a_terminal_also_stops_its_attached_job() {
    let (_cwd, pty, input, mut alive) = foreground_job();
    drop(input);
    drop(pty);
    let remaining = alive.read(&mut [0]).expect("job survived terminal drop");
    assert_eq!(remaining, 0);
}

#[cfg(target_os = "linux")]
#[test]
fn older_kernel_uses_only_the_pinned_leader_on_invalid_flags() {
    let group = libc::PIDFD_SIGNAL_PROCESS_GROUP;
    for (error, expected) in [
        (None, vec![group]),
        (Some(libc::EINVAL), vec![group, 0]),
        (Some(libc::ESRCH), vec![group]),
        (Some(libc::EPERM), vec![group]),
        (Some(libc::ENOSYS), vec![group]),
    ] {
        let mut calls = Vec::new();
        signal_foreground(|flags| {
            calls.push(flags);
            match error {
                Some(code) => Err(Error::from_raw_os_error(code)),
                None => Ok(()),
            }
        });
        assert_eq!(calls, expected);
    }
}

/// Whoever types still has the terminal open, so the kernel says nothing by itself.
#[test]
fn the_program_of_an_agent_can_save_when_its_terminal_closes() {
    let dir = tempfile::tempdir().unwrap();
    let words = "trap 'echo saved > saved.txt; exit 0' HUP; echo \"$MINE$GONE.\"; while :; do sleep 0.05; done";
    let what = crate::InTerminal {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), words.into()],
        env: vec![("MINE".into(), "ready".into())],
        gone: vec!["GONE".into()],
        name: "sh",
        home: dir.path().into(),
    };
    let (pty, output, _input) = start(dir.path(), &what, (80, 24)).unwrap();
    until(&mut BufReader::new(output), "ready.");
    let (pty, code) = wait_after(pty, Pty::leave);
    assert_eq!(code, Some(0));
    assert!(pty.programs().is_empty());
    let saved = std::fs::read_to_string(dir.path().join("saved.txt")).unwrap();
    assert_eq!(saved, "saved\n");
}

/// The settings that a terminal of this system reads, and letters with accents.
#[test]
fn the_shell_reads_the_settings_of_the_user() {
    let (shell, file) = if cfg!(target_os = "macos") {
        ("/bin/zsh", ".zprofile")
    } else {
        ("/bin/bash", ".bashrc")
    };
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(file), "export WORD=café\n").unwrap();
    let env = [
        (
            "HOME".to_string(),
            home.path().to_string_lossy().into_owned(),
        ),
        (
            "ZDOTDIR".to_string(),
            home.path().to_string_lossy().into_owned(),
        ),
    ];
    let terminal = Terminal {
        cwd: home.path(),
        env: &env,
        size: (120, 30),
    };
    let (pty, output, mut input) = terminal.chosen(Path::new(shell)).unwrap();
    assert_eq!(pty.shell, shell.rsplit('/').next().unwrap());
    // What it's asked comes back on the screen too, so the answer has to differ from it.
    input
        .write_all(b"echo \"<$WORD> $(printf %s \"$WORD\" | wc -m | tr -d ' ')\"\n")
        .unwrap();
    // Four letters, though the word is five bytes.
    until(&mut BufReader::new(output), "<café> 4");
    pty.end();
}
