//! Real programs without a window, each on a free port. Their job ends them, also when a test fails.

use super::*;
use crate::job::command;
use std::net::{TcpListener, TcpStream};
use tokio::process::Child;

/// One that nobody uses, below those that Windows hands out.
fn port() -> u16 {
    static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
    let from = 20000 + (std::process::id() % 400) as u16 * 50;
    loop {
        let port = from + NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

fn powershell(script: &str) -> Child {
    let mut c = command("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

fn serve(port: u16) -> String {
    format!(
        "$l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, {port}); $l.Start(); \
         while ($true) {{ $c = $l.AcceptTcpClient(); $c.Close() }}"
    )
}

async fn until(what: &str, is: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !is() {
        assert!(Instant::now() < end, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn open(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).is_ok()
}

fn command_step(id: &str, title: &str) -> protocol::Step {
    protocol::Step {
        id: id.into(),
        kind: StepKind::Command,
        title: title.into(),
        why: None,
        file: None,
        diff: None,
        more: vec![],
    }
}

fn done(id: &str, ok: bool, output: &str) -> Body {
    let (step, output) = (command_step(id, "x"), Some(output.into()));
    Body::StepDone {
        step,
        ok,
        ms: 1,
        output,
        full: None,
        code: None,
    }
}

#[tokio::test]
async fn what_serves_goes_on_and_the_rest_ends() {
    let port = port();
    // As an agent does it: a shell that starts both and is gone then.
    let parent = powershell("Start-Sleep 300");
    let job = Arc::new(
        Job::new(&parent)
            .unwrap()
            .runs_for(Path::new("C:\\kept-test")),
    );
    let (server, busy) = (
        powershell(&serve(port)),
        powershell("while ($true) { Start-Sleep -Milliseconds 20 }"),
    );
    for child in [&server, &busy] {
        job.add(child.id().unwrap()).unwrap();
    }
    until("it doesn't serve", || open(port)).await;

    let seen = Seen::default();
    let kept = seen.go_on(&job, &[]);
    assert_eq!(kept.len(), 1, "{kept:?}");
    let one = &kept[0];
    assert_eq!(one.serves().ports, [port]);
    assert!(one.programs().contains(&server.id().unwrap()));
    assert!(!one.programs().contains(&busy.id().unwrap()));
    // What goes on isn't taken twice, and the end of the agent leaves it alone.
    assert!(seen.go_on(&job, &[]).is_empty());
    job.end_others(&[parent.id().unwrap()]);
    until("the busy one goes on", || {
        !job.programs().contains(&busy.id().unwrap())
    })
    .await;
    assert!(job.programs().contains(&parent.id().unwrap()));
    job.end();
    until("the parent goes on", || {
        !job.programs().contains(&parent.id().unwrap())
    })
    .await;
    drop(job);
    assert!(open(port) && one.serves().ports == [port]);
    // Nobody is above it anymore, and still it's known as one of an agent.
    assert!(crate::is_ours(server.id().unwrap()));
    assert!(!crate::is_ours(std::process::id()));
    assert!(crate::running(Path::new("C:\\kept-test")).contains(&server.id().unwrap()));

    // A pause: it doesn't answer, and goes on after that.
    let pause = one.pause();
    let mut quiet = TcpStream::connect(("127.0.0.1", port)).unwrap();
    quiet
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let read = std::io::Read::read(&mut quiet, &mut [0]);
    assert!(read.is_err(), "{read:?}");
    drop(pause);
    quiet
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    assert!(
        !matches!(std::io::Read::read(&mut quiet, &mut [0]), Err(e) if e.kind() == std::io::ErrorKind::TimedOut)
    );

    // Again, exactly as it was.
    let run = one.run.clone().expect("how it was started");
    assert!(
        run.line.contains("TcpListener") && run.exe.ends_with("powershell.exe"),
        "{run:?}"
    );
    let (tell, mut told) = tokio::sync::oneshot::channel();
    one.when_one_ends(move || tell.send(()).unwrap_or(()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(told.try_recv().is_err());
    one.end();
    assert!(one.programs().is_empty());
    until("it still listens", || !open(port)).await;
    tokio::time::timeout(Duration::from_secs(5), told)
        .await
        .unwrap()
        .unwrap();
    let again = start_again(&run, &[port], &std::env::temp_dir(), &[]).unwrap();
    until("it doesn't serve again", || open(port)).await;
    assert_eq!(again.serves().ports, [port]);
    drop(again);
    until("it goes on without its owner", || !open(port)).await;
}

#[tokio::test]
async fn a_port_of_windows_only_counts_when_the_agent_named_it() {
    let free = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    assert!(free >= HANDED_OUT, "this computer hands out others");
    // The number isn't in its own command line either.
    let script = serve(0).replace("0); $l.Start()", "[int]$env:ANY_PORT); $l.Start()");
    let mut c = command("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .env("ANY_PORT", free.to_string());
    let child = c
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let job = Arc::new(Job::new(&child).unwrap());
    until("it doesn't serve", || open(free)).await;
    let seen = Seen::default();
    assert!(seen.go_on(&job, &[]).is_empty());
    seen.hear(&Body::StepStarted {
        step: command_step("1", "$env:ANY_PORT = 1; node x.js"),
    });
    seen.hear(&Body::Agent {
        id: "a".into(),
        text: format!("It runs at http://localhost:{free}/."),
    });
    let kept = seen.go_on(&job, &[]);
    assert_eq!(kept.len(), 1);
    // What its command set goes along the next time, and nothing else of its environment.
    let env = &kept[0].run.as_ref().unwrap().env;
    assert_eq!(*env, [("ANY_PORT".to_string(), free.to_string())]);
}

#[tokio::test]
async fn what_a_command_without_time_left_behind_ends() {
    let port = port();
    let seen = Seen::default();
    seen.hear(&Body::StepStarted {
        step: command_step("1", "npm test"),
    });
    let child = powershell(&serve(port));
    let job = Arc::new(Job::new(&child).unwrap());
    until("it doesn't serve", || open(port)).await;
    seen.hear(&done("1", false, "Command timed out after 2m 0s"));
    assert!(seen.go_on(&job, &[]).is_empty());
    // The next turn begins without that.
    seen.hear(&Body::TurnStarted {});
    assert_eq!(seen.go_on(&job, &[]).len(), 1);
}

#[tokio::test]
async fn one_that_still_starts_gets_time_when_its_address_was_named() {
    let port = port();
    let child = powershell(&format!("Start-Sleep 2; {}", serve(port)));
    let job = Arc::new(Job::new(&child).unwrap());
    let seen = Seen::default();
    assert!(seen.go_on(&job, &[]).is_empty());
    seen.hear(&Body::Agent {
        id: "a".into(),
        text: format!("Open http://127.0.0.1:{port} to play."),
    });
    let kept = seen.go_on(&job, &[]);
    assert_eq!(kept[0].expects, [port]);
    assert!(kept[0].serves().nothing());
    until("it never serves", || !kept[0].serves().nothing()).await;
}

#[tokio::test]
async fn why_it_did_not_start_is_its_last_line() {
    let run = Run {
        exe: "powershell.exe".into(),
        line: "\"C:\\x\\powershell.exe\" -NoProfile -NonInteractive -Command \"'one'; ''; 'port 1234 is taken'\"".into(),
        folder: "C:\\not there".into(),
        env: vec![],
    };
    let kept = start_again(&run, &[1234], &std::env::temp_dir(), &[]).unwrap();
    until("it goes on", || {
        kept.programs().is_empty() && kept.last_line().is_some()
    })
    .await;
    assert_eq!(kept.last_line().as_deref(), Some("port 1234 is taken"));
    let gone = Run {
        exe: "C:\\not there.exe".into(),
        line: "\"C:\\not there.exe\" x".into(),
        ..Run::default()
    };
    let e = start_again(&gone, &[], &std::env::temp_dir(), &[]).unwrap_err();
    assert_eq!(
        cannot(&e),
        "The program that started it isn't there anymore."
    );
}

#[test]
fn addresses_and_commands_are_read_well() {
    let text = "Open [the game](http://localhost:8765/snake.html) or HTTP://127.0.0.1:3000. Not mylocalhost:1, 10.0.0.0:80, \
                localhost:99999 or localhost. Again localhost:8765, and http://[::1]:4000";
    assert_eq!(addresses(text), [8765, 3000, 4000]);
    assert_eq!(
        names_set("$env:PORT = 3000; HOST=x npm start; a == b"),
        ["PORT", "HOST", "a"]
    );
    let short = |line: &str| {
        Run {
            line: line.into(),
            ..Run::default()
        }
        .short()
    };
    let npm = r#""C:\Program Files\nodejs\node.exe" "C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js" run dev"#;
    assert_eq!(short(npm), "npm run dev");
    assert_eq!(
        short(r#""C:\Python\python.exe" -m http.server 8765"#),
        "python -m http.server 8765"
    );
    assert_eq!(
        short(r"node C:\work\server.js --port 1"),
        "node server.js --port 1"
    );
    assert_eq!(short("node"), "node");
    assert_eq!(plain("\u{1b}[31mError\u{1b}[0m: no\r\n"), "Error: no\n\n");
}
