//! What Claude started in the background and somebody can use goes on after the turn, and after Claude itself.

use super::*;

async fn free() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

async fn visit(port: u16) -> bool {
    let get = async {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        s.write_all(b"GET / HTTP/1.0\r\nHost: x\r\n\r\n")
            .await
            .ok()?;
        let mut all = String::new();
        s.read_to_string(&mut all).await.ok()?;
        all.contains("200 OK").then_some(())
    };
    timeout(Duration::from_secs(5), get)
        .await
        .ok()
        .flatten()
        .is_some()
}

fn background(line: &str) -> Value {
    tool(
        "Bash",
        json!({ "command": line, "description": "x", "run_in_background": true }),
    )
}

fn kept(chat: &Chat) -> Vec<Arc<Kept>> {
    let of = |o: &Out| match o {
        Out::Kept { programs } => programs.clone(),
        _ => vec![],
    };
    chat.all.iter().flat_map(of).collect()
}

async fn begins_by_itself(chat: &mut Chat) -> bool {
    let begins = |o: &Out| {
        matches!(
            o,
            Out::Body {
                body: Body::TurnStarted {},
                ..
            }
        )
    };
    timeout(Duration::from_secs(6), chat.until(begins))
        .await
        .is_ok()
}

/// With the server that many answers really use. It needs Python.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn a_website_goes_on_after_its_turn_and_after_claude() {
    let (one, two) = (free().await, free().await);
    let place = Place::new();
    let server = format!("python -m http.server {one} --bind 127.0.0.1");
    let api = Api::start(vec![
        (
            "game",
            vec![
                says(vec![
                    background(&server),
                    background("while true; do echo x >> busy.txt; sleep 0.1; done"),
                ]),
                says(vec![bash("sleep 3")]),
                says(vec![words(&format!("Play it at http://localhost:{one}"))]),
            ],
        ),
        (
            "next",
            vec![
                says(vec![background(&format!(
                    "python -m http.server {two} --bind 127.0.0.1"
                ))]),
                says(vec![bash("sleep 3; echo x > there; sleep 60")]),
            ],
        ),
    ])
    .await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "run:game", When::WhenDone);
    let end = chat.allow_all().await;
    assert!(matches!(end, Body::TurnDone { .. }), "{end:?}");
    let first = kept(&chat);
    assert_eq!(first.len(), 1, "{:#?}", chat.all);
    assert_eq!(first[0].serves().ports, [one]);
    println!("{:?}", first[0].run);
    assert_eq!(first[0].run.as_ref().unwrap().short(), server);
    assert!(visit(one).await);
    let busy = place.project("busy.txt");
    assert!(
        size(&busy) > 0 && !grows(&[busy]).await,
        "what serves nothing goes on"
    );
    assert!(!begins_by_itself(&mut chat).await, "{:#?}", chat.all);

    // Stop ends what its own turn started, and nothing of the turn before.
    chat.send("m2", "run:next", When::WhenDone);
    let begun = Instant::now();
    while !place.has("there") {
        assert!(begun.elapsed() < Duration::from_secs(40), "{:#?}", chat.all);
        if let Out::Step { ask, .. } = timeout(Duration::from_secs(1), chat.next())
            .await
            .unwrap_or(Out::Read { id: "x".into() })
        {
            chat.say(In::Allow { ask });
        }
    }
    assert!(visit(two).await);
    chat.say(In::Stop);
    chat.until(ended).await;
    assert!(!visit(two).await, "Stop left its server");
    assert!(visit(one).await, "Stop ended the server of the turn before");

    chat.say(In::Close);
    assert_eq!(chat.gone().await, None);
    sleep(Duration::from_secs(1)).await;
    assert!(visit(one).await && visit(one).await, "it ended with Claude");
    // It goes as soon as nobody holds it.
    drop(first);
    chat.all.clear();
    sleep(Duration::from_secs(1)).await;
    assert!(!visit(one).await);
}

/// The user stops it while Claude is still there. That isn't a reason for Claude to begin to work.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn claude_does_not_begin_when_its_website_is_stopped() {
    let port = free().await;
    let place = Place::new();
    let server = format!("python -m http.server {port} --bind 127.0.0.1");
    let api = Api::start(vec![(
        "game",
        vec![
            // Another one just before it, which ends with the turn: they may not be taken for each other.
            says(vec![
                background("while true; do echo x >> busy.txt; sleep 0.1; done"),
                background(&server),
            ]),
            says(vec![bash("sleep 3")]),
        ],
    )])
    .await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("m", "run:game", When::WhenDone);
    chat.allow_all().await;
    let one = kept(&chat).remove(0);
    assert!(!grows(&[place.project("busy.txt")]).await);
    assert!(!begins_by_itself(&mut chat).await, "{:#?}", chat.all);
    assert!(visit(port).await, "it was taken for the other one");
    chat.say(In::Ends {
        program: one.clone(),
    });
    sleep(Duration::from_millis(300)).await;
    one.end();
    assert!(!begins_by_itself(&mut chat).await, "{:#?}", chat.all);
    assert!(!visit(port).await);
    chat.send("m2", "hi", When::WhenDone);
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
}
