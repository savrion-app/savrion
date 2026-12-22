use crate::pretend::{KEY, Services, picture, sound};
use crate::*;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn line(s: &Services, service: Service) -> Line {
    Line {
        service,
        key: Secret::new(KEY).unwrap(),
        site: Site::pretend(s.port),
    }
}

fn words(words: &str) -> Draw {
    Draw {
        words: words.into(),
        from: None,
        shape: Some(Shape::Wide),
        model: String::new(),
    }
}

#[test]
fn a_key_is_never_printed() {
    let s = Services::start();
    let l = line(&s, Service::OpenAi);
    assert!(!format!("{l:?} {:?}", l.key).contains("made-up"));
    for bad in [
        "",
        "short",
        "has a space in it",
        "has\"quote-and-more",
        "has\\slash-and-more",
        "two\nlines-and-more",
        "kéy-with-more",
    ] {
        assert!(Secret::new(bad).is_none(), "{bad}");
    }
    let hidden = l.key.hide(&format!(
        "wrong key {KEY}, {}*** and ***{}",
        &KEY[..8],
        &KEY[KEY.len() - 4..]
    ));
    assert_eq!(hidden, "wrong key [key], [key]*** and ***[key]");
}

/// The addresses of the services stand in the program, and are safe ones.
#[test]
fn each_service_has_one_address() {
    for (s, url) in ALL.iter().zip([
        "https://api.openai.com/x",
        "https://openrouter.ai/x",
        "https://api.elevenlabs.io/x",
    ]) {
        assert_eq!(Site::default().url(*s, "/x"), url);
        assert_eq!(Service::from_id(s.id()), Some(*s));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_is_tried_without_paying() {
    let s = Services::start();
    for (service, about) in [
        (Service::OpenAi, None),
        (Service::OpenRouter, Some("$12.50 left on this key")),
        (Service::ElevenLabs, Some("27,500 credits left")),
    ] {
        assert_eq!(line(&s, service).check().await, Ok(about.map(Into::into)));
        let wrong = Line {
            key: Secret::new("made-up-wrong-key").unwrap(),
            ..line(&s, service)
        };
        assert_eq!(wrong.check().await, Err(Trouble::WrongKey));
    }
    assert!(
        s.heard()
            .iter()
            .all(|h| h.body.is_null() && h.head.starts_with("GET "))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn both_services_make_and_change_a_picture() {
    let s = Services::start();
    for service in [Service::OpenAi, Service::OpenRouter] {
        let l = line(&s, service);
        let made = draw(&l, &words("a red fox"), &|_| {}).await.unwrap();
        assert_eq!((made.bytes, made.kind), (picture(), Kind::Png));
        let cost = match service {
            Service::OpenAi => Cost {
                usd: Some((50.0 * 5.0 + 1000.0 * 30.0) / 1e6),
                credits: None,
                about: true,
            },
            _ => Cost {
                usd: Some(0.04),
                credits: None,
                about: false,
            },
        };
        assert_eq!(made.cost, cost);
        draw(
            &l,
            &Draw {
                from: Some(picture()),
                shape: None,
                ..words("make it blue")
            },
            &|_| {},
        )
        .await
        .unwrap();
        // Only a picture goes out, whatever path an agent named.
        let text = Draw {
            from: Some(b"API_KEY=secret".to_vec()),
            ..words("x")
        };
        assert!(matches!(
            draw(&l, &text, &|_| {}).await,
            Err(Trouble::Here(_))
        ));
    }
    let heard: Vec<_> = s
        .heard()
        .into_iter()
        .filter(|h| h.head.starts_with("POST"))
        .collect();
    assert_eq!(heard.len(), 4);
    let url = &heard[1].body["images"][0]["image_url"];
    assert!(url.as_str().unwrap().starts_with("data:image/png;base64,"));
    assert_eq!(heard[0].body["size"], "1536x1024");
    assert_eq!(heard[1].body["size"], "auto");
    assert_eq!(
        (
            &heard[2].body["aspect_ratio"],
            &heard[2].body["output_format"]
        ),
        (&json!("3:2"), &Value::Null)
    );
    assert_eq!(
        &heard[3].body["input_references"][0]["image_url"]["url"],
        url
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_comes_in_steps_where_a_service_does_that() {
    let s = Services::start();
    let l = line(&s, Service::OpenAi);
    let got = std::sync::Mutex::new(vec![]);
    let hear = |b: Vec<u8>| got.lock().unwrap().push(b);
    let n = || std::mem::take(&mut *got.lock().unwrap()).len();
    let made = draw(&l, &words("a red fox"), &hear).await.unwrap();
    assert_eq!((made.bytes, made.size), (picture(), [1, 1]));
    assert!(made.cost.usd.is_some());
    assert_eq!(n(), 2);
    // All at once is fine too, and a draft that isn't a picture is no draft.
    draw(&l, &words("a whole fox"), &hear).await.unwrap();
    assert_eq!(n(), 0);
    draw(&l, &words("bad draft"), &hear).await.unwrap();
    assert_eq!(n(), 0);
    let e = draw(&l, &words("breaks"), &hear).await.unwrap_err();
    assert_eq!(
        e,
        Trouble::Refused("The picture <b>broke</b> halfway.".into())
    );
    let e = draw(&l, &words("half"), &hear).await.unwrap_err();
    assert_eq!(e, Trouble::Odd("a whole answer"));
    n();

    // Of the models of OpenRouter, only one that says so is asked.
    let l = line(&s, Service::OpenRouter);
    draw(&l, &words("a red fox"), &hear).await.unwrap();
    assert_eq!(n(), 0);
    let other = Draw {
        model: "bytedance-seed/seedream-5-5".into(),
        ..words("a red fox")
    };
    draw(&l, &other, &hear).await.unwrap();
    assert_eq!(n(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_models_that_can_be_used_are_offered() {
    let s = Services::start();
    let l = line(&s, Service::OpenRouter);
    let all = picture_models(&l).await.unwrap();
    let ids: Vec<_> = all.iter().map(|m| (m.id.as_str(), m.changes)).collect();
    assert_eq!(
        ids,
        [
            ("google/gemini-nano-banana-3", true),
            ("bytedance-seed/seedream-5-5", true),
            ("recraft/recraft-v2", false)
        ]
    );
    let cannot = Draw {
        from: Some(picture()),
        model: "recraft/recraft-v2".into(),
        ..words("x")
    };
    assert!(
        matches!(draw(&l, &cannot, &|_| {}).await, Err(Trouble::Here(t)) if t.contains("only make new pictures"))
    );
    let agents: Vec<_> = l
        .agent_models()
        .await
        .unwrap()
        .into_iter()
        .map(|m| (m.id, m.efforts.len()))
        .collect();
    assert_eq!(
        agents,
        [("z-ai/glm-5.4".into(), 3), ("qwen/qwen4-max".into(), 3)]
    );
    assert!(
        !is_model("a b")
            && !is_model("../x")
            && !is_model("a\"b")
            && is_model("~openai/gpt-latest")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_goes_wrong_has_plain_words() {
    let s = Services::start();
    for service in [Service::OpenAi, Service::OpenRouter] {
        let l = line(&s, service);
        for (say, want) in [
            ("no credit", Trouble::NoCredit),
            ("busy", Trouble::Busy),
            ("down", Trouble::Down),
        ] {
            assert_eq!(
                draw(&l, &words(say), &|_| {}).await.unwrap_err(),
                want,
                "{service:?} {say}"
            );
        }
        let Err(Trouble::Refused(why)) = draw(&l, &words("refused"), &|_| {}).await else {
            panic!()
        };
        assert_eq!(why, "Your request was <b>refused</b> by the safety system.");
        // Hostile answers: never a file, never a second address.
        for bad in ["svg", "html", "huge", "link", "cut", "moved"] {
            let e = draw(&l, &words(bad), &|_| {}).await.unwrap_err();
            assert!(
                matches!(e, Trouble::Odd(_) | Trouble::Refused(_)),
                "{bad} {e:?}"
            );
        }
    }
    let l = line(&s, Service::ElevenLabs);
    for (say, want) in [
        ("no credit", Trouble::NoCredit),
        ("busy", Trouble::Busy),
        ("down", Trouble::Down),
        ("html", Trouble::Odd("sound")),
    ] {
        assert_eq!(speak(&l, say, "Voice1").await.unwrap_err(), want, "{say}");
    }
    let nobody = Line {
        site: Site::pretend(9),
        ..l
    };
    let e = nobody.check().await.unwrap_err();
    assert_eq!(e, Trouble::Away);
    assert!(e.say(Service::ElevenLabs).contains("internet"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_is_spoken() {
    let s = Services::start();
    let l = line(&s, Service::ElevenLabs);
    let all = voices(&l).await.unwrap();
    assert_eq!(all.len(), 2, "one has a name that would change the address");
    assert_eq!(
        (all[0].name.as_str(), all[0].about.as_str()),
        ("Alice", "female, british, narrative story")
    );
    let said = speak(&l, "Hello there", &all[0].id).await.unwrap();
    assert_eq!(
        (said.bytes, said.kind, said.cost.credits),
        (sound(), Kind::Mp3, Some(11.0))
    );
    assert!(
        s.heard()
            .last()
            .unwrap()
            .path
            .starts_with("/elevenlabs/v1/text-to-speech/Voice1?")
    );
    for (text, voice) in [
        ("x", "../../v1/user"),
        ("x", "a?b"),
        ("x", ""),
        (&"x".repeat(LONGEST + 1), "Voice1"),
    ] {
        assert!(matches!(
            speak(&l, text, voice).await,
            Err(Trouble::Here(_))
        ));
    }
}

/// Stop: the request ends at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_one_can_be_stopped() {
    let s = Services::start();
    let l = line(&s, Service::OpenAi);
    let began = Instant::now();
    let slow = words("slow");
    let ended =
        tokio::time::timeout(std::time::Duration::from_secs(1), draw(&l, &slow, &|_| {})).await;
    assert!(ended.is_err() && began.elapsed().as_secs() < 3);
}

struct Two {
    line: Mutex<Result<Line, String>>,
    spent: Mutex<Vec<Option<f64>>>,
}

impl Rules for Two {
    fn line(&self) -> Result<Line, String> {
        self.line.lock().unwrap().clone()
    }
    fn spent(&self, usd: Option<f64>) {
        self.spent.lock().unwrap().push(usd);
    }
}

async fn send(address: &str, text: String) -> String {
    let mut to = TcpStream::connect(address.strip_prefix("http://").unwrap())
        .await
        .unwrap();
    to.write_all(text.as_bytes()).await.unwrap();
    let mut all = vec![];
    let _ = to.read_to_end(&mut all).await;
    String::from_utf8_lossy(&all).into_owned()
}

fn post(path: &str, address: &str, word: &str, more: &str, body: &str) -> String {
    let host = address.strip_prefix("http://").unwrap();
    format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {word}\r\n{more}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_uses_openrouter_without_the_key() {
    let s = Services::start();
    let two = Arc::new(Two {
        line: Mutex::new(Ok(line(&s, Service::OpenRouter))),
        spent: Mutex::default(),
    });
    let gate = Gate::open(two.clone()).await.unwrap();
    let pass = gate.pass().unwrap();
    let (at, word) = (pass.address.clone(), pass.word.clone());
    assert!(!word.contains("made-up"));
    let chat = "/api/v1/chat/completions";
    let body = json!({ "model": "z-ai/glm-5.4", "messages": [], "stream": true }).to_string();
    let said = send(&at, post(chat, &at, &word, "", &body)).await;
    assert!(
        said.starts_with("HTTP/1.1 200") && said.contains("Hello") && said.ends_with("0\r\n\r\n"),
        "{said}"
    );
    let plain = json!({ "model": "z-ai/glm-5.4" }).to_string();
    assert!(
        send(&at, post(chat, &at, &word, "", &plain))
            .await
            .contains("Hello")
    );
    send(&at, post("/api/v1/responses", &at, &word, "", &body)).await;
    // In pieces, as some programs send it.
    let (a, b) = body.split_at(9);
    let host = at.strip_prefix("http://").unwrap();
    let pieces = format!(
        "POST {chat} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {word}\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n",
        a.len(),
        b.len()
    );
    assert!(send(&at, pieces).await.contains("Hello"));
    assert_eq!(
        s.heard().last().unwrap().body,
        serde_json::from_str::<Value>(&body).unwrap()
    );
    assert_eq!(
        *two.spent.lock().unwrap(),
        [0.01, 0.03, 0.02, 0.01].map(Some)
    );

    // Strangers: no word, a wrong one, a website, another name for this computer, and what isn't for a model.
    let before = s.heard().len();
    for (asks, want) in [
        (post(chat, &at, "", "", &body), "401"),
        (post(chat, &at, "savrion-guess", "", &body), "401"),
        (
            post(chat, &at, &word, "Origin: https://evil.example\r\n", &body),
            "401",
        ),
        (
            post(chat, &at, &word, "Sec-Fetch-Site: cross-site\r\n", &body),
            "401",
        ),
        (post(chat, "http://evil.example", &word, "", &body), "401"),
        (post("/api/v1/key", &at, &word, "", &body), "404"),
        (post("/api/v1/images", &at, &word, "", &body), "404"),
        (
            post(
                "http://evil.example/api/v1/chat/completions",
                &at,
                &word,
                "",
                &body,
            ),
            "404",
        ),
        (post("/api/v1/../../v1/key", &at, &word, "", &body), "404"),
        (
            post(chat, &at, &word, "Transfer-Encoding: chunked\r\n", &body),
            "400",
        ),
    ] {
        let said = send(&at, asks.clone()).await;
        assert!(
            said.starts_with(&format!("HTTP/1.1 {want}")) && !said.contains("made-up"),
            "{asks}\n{said}"
        );
    }
    let twice = post(
        chat,
        &at,
        &word,
        &format!("Authorization: Bearer {word}\r\n"),
        &body,
    );
    assert_eq!(send(&at, twice).await, "");
    assert_eq!(s.heard().len(), before, "nothing of that went out");

    // The limit of the user, or no connection anymore.
    *two.line.lock().unwrap() = Err("Your limit of $5 a month for OpenRouter is reached.".into());
    let said = send(&at, post(chat, &at, &word, "", &body)).await;
    assert!(
        said.starts_with("HTTP/1.1 402") && said.contains("Your limit"),
        "{said}"
    );

    // A chat that ended takes its word along.
    *two.line.lock().unwrap() = Ok(line(&s, Service::OpenRouter));
    drop(pass);
    assert!(
        send(&at, post(chat, &at, &word, "", &body))
            .await
            .starts_with("HTTP/1.1 401")
    );
}

/// The agent hangs up: then the request at the service ends too.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_ends_with_the_agent() {
    let s = Services::start();
    let two = Arc::new(Two {
        line: Mutex::new(Ok(line(&s, Service::OpenRouter))),
        spent: Mutex::default(),
    });
    let gate = Gate::open(two).await.unwrap();
    let pass = gate.pass().unwrap();
    let body = json!({ "model": "endless", "stream": true }).to_string();
    let mut to = TcpStream::connect(pass.address.strip_prefix("http://").unwrap())
        .await
        .unwrap();
    to.write_all(
        post(
            "/api/v1/chat/completions",
            &pass.address,
            &pass.word,
            "",
            &body,
        )
        .as_bytes(),
    )
    .await
    .unwrap();
    let mut some = [0; 512];
    assert!(to.read(&mut some).await.unwrap() > 0);
    drop(to);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    drop(gate);
}

/// Codex hangs up as soon as it has the last event, and the price is in that one. What it cost counts once all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_price_counts_when_the_agent_hangs_up_at_once() {
    let s = Services::start();
    for late in [0, 5, 50, 300] {
        let two = Arc::new(Two {
            line: Mutex::new(Ok(line(&s, Service::OpenRouter))),
            spent: Mutex::default(),
        });
        let gate = Gate::open(two.clone()).await.unwrap();
        let pass = gate.pass().unwrap();
        let model = format!("late {late}");
        let body = json!({ "model": model, "stream": true }).to_string();
        for _ in 0..20 {
            let mut to = TcpStream::connect(pass.address.strip_prefix("http://").unwrap())
                .await
                .unwrap();
            let path = "/api/v1/responses";
            to.write_all(post(path, &pass.address, &pass.word, "", &body).as_bytes())
                .await
                .unwrap();
            let (mut all, mut part) = (vec![], [0; 4096]);
            while !String::from_utf8_lossy(&all).contains("\"cost\":0.02") {
                let n = to.read(&mut part).await.unwrap();
                assert!(n > 0, "it ended too early");
                all.extend_from_slice(&part[..n]);
            }
            drop(to);
        }
        // Longer than the service stays open, so one that counts twice shows too.
        tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        assert_eq!(*two.spent.lock().unwrap(), [Some(0.02); 20], "{late} ms");
    }
}

/// Nobody knows what these cost. That is told too, and only for what can have cost something.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_without_a_price_is_told_as_one() {
    let s = Services::start();
    let two = Arc::new(Two {
        line: Mutex::new(Ok(line(&s, Service::OpenRouter))),
        spent: Mutex::default(),
    });
    let gate = Gate::open(two.clone()).await.unwrap();
    let pass = gate.pass().unwrap();
    let ask = |model: &str| {
        let body = json!({ "model": model, "stream": true }).to_string();
        let path = "/api/v1/chat/completions";
        post(path, &pass.address, &pass.word, "", &body)
    };
    let told = || std::mem::take(&mut *two.spent.lock().unwrap());
    send(&pass.address, ask("no price")).await;
    assert_eq!(told(), [None]);
    // A no, and what only looks.
    for model in ["busy", "down", "refused", "no credit"] {
        send(&pass.address, ask(model)).await;
    }
    let models = ask("").replacen("POST /api/v1/chat/completions", "GET /api/v1/models", 1);
    assert!(send(&pass.address, models).await.contains("glm"));
    assert!(told().is_empty());
    // The agent stops it halfway, and before the first word.
    for (model, words) in [("endless", true), ("slow", false)] {
        let mut to = TcpStream::connect(pass.address.strip_prefix("http://").unwrap())
            .await
            .unwrap();
        to.write_all(ask(model).as_bytes()).await.unwrap();
        if words {
            assert!(to.read(&mut [0; 512]).await.unwrap() > 0);
        }
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        drop(to);
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        assert_eq!(told(), [None], "{model}");
    }
}

/// What a program of the user can read of another one: its arguments and its environment. The key isn't in there.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn the_key_isnt_in_the_program_that_sends_it() {
    let s = Services::start();
    let l = line(&s, Service::OpenAi);
    let sending = tokio::spawn(async move { draw(&l, &words("slow"), &|_| {}).await });
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    let mut seen = 0;
    for p in std::fs::read_dir("/proc").unwrap().flatten() {
        let read = |f: &str| std::fs::read(p.path().join(f)).unwrap_or_default();
        let (args, env) = (read("cmdline"), read("environ"));
        if String::from_utf8_lossy(&args).contains("--config") {
            seen += 1;
            assert!(
                !String::from_utf8_lossy(&args).contains(KEY)
                    && !String::from_utf8_lossy(&env).contains(KEY)
            );
        }
    }
    assert!(seen > 0);
    sending.await.unwrap().unwrap();
}
