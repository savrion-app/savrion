//! What Codex started and somebody can use goes on after the turn, and after Codex itself.

use super::*;
use agents::Kept;

/// A website in PowerShell, so that no other program is needed. It writes a line for each visit, as most servers do.
const SERVE: &str = "param($port, $mark)\n\
    $PID | Set-Content -Encoding ascii $mark\n\
    $l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $port); $l.Start()\n\
    while ($true) { $c = $l.AcceptTcpClient(); $s = $c.GetStream(); [Console]::Out.WriteLine('a visit')\n\
    $b = [Text.Encoding]::ASCII.GetBytes(\"HTTP/1.1 200 OK`r`nContent-Length: 4`r`nConnection: close`r`n`r`nplay\")\n\
    $null = $s.Read((New-Object byte[] 4096), 0, 4096); $s.Write($b, 0, $b.Length); $c.Close() }\n";

async fn free() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

async fn visit(port: u16) -> Option<String> {
    let get = async {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .ok()?;
        let mut all = String::new();
        s.read_to_string(&mut all).await.ok()?;
        all.contains("200 OK").then_some(all)
    };
    timeout(Duration::from_secs(5), get).await.ok().flatten()
}

/// As Codex does it on Windows. `apart`: in a hidden window of its own. Otherwise it shares the output of the command.
fn start_it(port: u16, mark: &str, apart: bool) -> String {
    let how = if apart {
        "-WindowStyle Hidden"
    } else {
        "-NoNewWindow"
    };
    format!(
        "Start-Process powershell {how} -ArgumentList '-NoProfile','-NonInteractive','-File','serve.ps1','{port}','{mark}'; \
         while (-not (Get-NetTCPConnection -LocalPort {port} -State Listen -ErrorAction SilentlyContinue)) {{ Start-Sleep -Milliseconds 100 }}"
    )
}

fn kept(chat: &Chat) -> Vec<Arc<Kept>> {
    let of = |o: &Out| match o {
        Out::Kept { programs } => programs.clone(),
        _ => vec![],
    };
    chat.all.iter().flat_map(of).collect()
}

/// Forgets what was heard, and with it every program that only this test still held.
async fn let_go(chat: &mut Chat, program: &Program) {
    chat.all.clear();
    let end = Instant::now() + Duration::from_secs(5);
    while program.runs() {
        assert!(Instant::now() < end, "it goes on without an owner");
        sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn a_website_goes_on_after_its_turn_and_after_codex() {
    let (one, two, three) = (free().await, free().await, free().await);
    let script = format!(
        "text(await tools.shell_command({{ command: {} }}))",
        json!(start_it(three, "three", true))
    );
    let api = Api::start(vec![
        (
            "game",
            vec![
                vec![run(&start_it(one, "one", true))],
                vec![run(BACKGROUND)],
                vec![say("It runs.")],
            ],
        ),
        (
            "next",
            vec![
                vec![run(&start_it(two, "two", true))],
                vec![run("Start-Sleep 60")],
            ],
        ),
        (
            "script",
            vec![vec![custom("exec", &script)], vec![say("It runs too.")]],
        ),
    ])
    .await;
    let place = Place::new(&api);
    std::fs::write(place.at("project/serve.ps1"), SERVE).unwrap();
    let mut how = place.how(Setting::AskMe);
    how.model = Some("gpt-5.6-sol".into());
    how.effort = Some(Effort::High);
    let mut chat = Chat::start(how).await;
    chat.send("m", "run:game", When::Now);
    let end = chat.play(|_| true).await;
    assert!(matches!(end, Body::TurnDone { .. }), "{end:?}");
    let game = Program::of(&place.at("project/one")).await;
    let first = kept(&chat);
    assert_eq!(first.len(), 1, "{:#?}", chat.all);
    assert_eq!(first[0].serves().ports, [one]);
    assert!(
        !Program::of_gone(&place.at("project/child")),
        "what serves nothing goes on"
    );
    assert!(visit(one).await.is_some() && game.runs());
    let again = first[0].run.clone().unwrap();
    println!("started with: {again:?}");
    assert!(
        again.line.contains("serve.ps1") && again.folder.ends_with("project"),
        "{again:?}"
    );
    drop(first);

    // Stop ends what its own turn started, and nothing of the turn before.
    chat.send("m2", "run:next", When::Now);
    let (ask, _) = chat.step().await;
    chat.tell(In::Allow { ask });
    let second = Program::of(&place.at("project/two")).await;
    let (ask, _) = chat.step().await;
    chat.tell(In::Allow { ask });
    chat.until(|o| matches!(o, Out::Body { body: Body::StepStarted { step }, .. } if step.title.contains("Sleep 60"))).await;
    chat.tell(In::Stop);
    chat.until(ended).await;
    assert!(!second.runs(), "Stop left its server");
    assert!(
        game.runs() && visit(one).await.is_some(),
        "Stop ended the server of the turn before"
    );

    // A script of a newer model: after its turn Codex itself is ended and started again.
    chat.send("m3", "run:script", When::Now);
    let end = chat.play(|_| true).await;
    assert!(matches!(end, Body::TurnDone { .. }), "{end:?}");
    let third = Program::of(&place.at("project/three")).await;
    sleep(Duration::from_secs(3)).await;
    for (port, program) in [(one, &game), (three, &third)] {
        assert!(
            program.runs() && visit(port).await.is_some(),
            "{port} {:#?}",
            chat.all
        );
    }
    assert_eq!(kept(&chat).len(), 2);

    chat.tell(In::Close);
    assert_eq!(chat.gone().await, None);
    sleep(Duration::from_secs(1)).await;
    assert!(
        visit(one).await.is_some() && visit(three).await.is_some(),
        "it ended with Codex"
    );
    place.check();
    let_go(&mut chat, &game).await;
    let_go(&mut chat, &third).await;
    assert!(visit(one).await.is_none() && visit(three).await.is_none());
}

/// `-NoNewWindow` shares the output of the command. Says how far that gets: Codex reads it no more after the step.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn one_that_shares_the_output_of_its_command() {
    let port = free().await;
    let api = Api::start(vec![(
        "game",
        vec![
            vec![run(&start_it(port, "one", false))],
            vec![say(&format!("It runs at http://localhost:{port}"))],
        ],
    )])
    .await;
    let place = Place::new(&api);
    std::fs::write(place.at("project/serve.ps1"), SERVE).unwrap();
    let mut chat = place.chat(Setting::AskMe).await;
    chat.send("m", "run:game", When::Now);
    chat.play(|_| true).await;
    let game = Program::of(&place.at("project/one")).await;
    println!(
        "after the turn: runs {} answers {}",
        game.runs(),
        visit(port).await.is_some()
    );
    chat.tell(In::Close);
    chat.gone().await;
    println!(
        "after Codex: runs {} answers {}",
        game.runs(),
        visit(port).await.is_some()
    );
    println!("{:?} {:?}", kept(&chat), chat.done());
    assert!(game.runs());
    let_go(&mut chat, &game).await;
    place.check();
}

/// A test that hangs with a server of its own isn't something to keep.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn a_server_of_a_command_that_ran_out_of_time_ends() {
    let port = free().await;
    let line = format!("{}; Start-Sleep 60", start_it(port, "one", true));
    let late = call(
        "shell_command",
        json!({ "command": line, "timeout_ms": 9000 }),
    );
    let api = Api::start(vec![(
        "late",
        vec![vec![late], vec![say("The test hangs.")]],
    )])
    .await;
    let place = Place::new(&api);
    std::fs::write(place.at("project/serve.ps1"), SERVE).unwrap();
    let mut chat = place.chat(Setting::AskMe).await;
    chat.send("m", "run:late", When::Now);
    chat.play(|_| true).await;
    println!(
        "{:?}",
        chat.bodies()
            .filter(|b| matches!(b, Body::StepDone { .. }))
            .collect::<Vec<_>>()
    );
    let game = Program::of_gone(&place.at("project/one"));
    assert!(!game && visit(port).await.is_none() && kept(&chat).is_empty());
    chat.close(&place).await;
}
