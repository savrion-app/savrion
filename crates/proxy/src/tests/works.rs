//! What has to work, the secret, the list and the company proxy.

use super::*;

#[tokio::test]
async fn http_goes_through_and_is_counted() {
    let mut t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let said = t
        .say("POST http://Shop.NL./a?b=1 HTTP/1.1\r\nHost: shop.nl\r\nContent-Length: 3\r\nX-Mine: 1\r\nConnection: X-Mine, keep-alive\r\nX-Other: 2\r\n\r\nabc")
        .await;
    assert!(said.starts_with("HTTP/1.1 200 OK\r\n") && said.ends_with("\r\n\r\nhi"));
    let want = "POST /a?b=1 HTTP/1.1\r\nHost: shop.nl\r\nContent-Length: 3\r\nConnection: close\r\nX-Other: 2\r\n\r\nabc";
    assert_eq!(server.got(), [want]);

    let open = t.events.recv().await.unwrap();
    assert_eq!((open.host.as_str(), open.port), ("shop.nl", 80));
    assert_eq!(open.what, What::Open);
    let done = t.events.recv().await.unwrap();
    assert_eq!(done.id, open.id);
    let counted = What::Done {
        sent: want.len() as u64,
        received: said.len() as u64,
        error: None,
    };
    assert_eq!(done.what, counted);
}

#[tokio::test]
async fn encrypted_traffic_passes_untouched() {
    let mut t = start(&["shop.nl"]).await;
    let server = fake("").await;
    t.at("shop.nl", &server);
    for cut in [9999, 20] {
        let mut bytes = client_hello(&["Shop.nl"], cut);
        bytes.extend((0..200_000u32).map(|i| i as u8));
        assert!(t.inside("shop.nl:443", &bytes).await == bytes);
        assert_eq!(t.event().await, What::Open);
        let n = bytes.len() as u64;
        let all = What::Done {
            sent: n,
            received: n,
            error: None,
        };
        assert_eq!(t.event().await, all);
    }
}

#[tokio::test]
async fn ssh_passes_and_unknown_protocols_do_not() {
    let t = start(&["git.nl:22", "git.nl"]).await;
    let server = fake("SSH-2.0-server\r\n").await;
    t.at("git.nl", &server);
    let ssh = b"SSH-2.0-x\r\n";
    let want = b"SSH-2.0-server\r\nSSH-2.0-x\r\n";
    assert_eq!(t.inside("git.nl:22", ssh).await, want);
    for odd in [
        &b"\x05\x01\x00\r\n\r\n"[..],
        b"\r\nGET / HTTP/1.1\r\n\r\n",
        b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n",
    ] {
        let said = t.inside("git.nl:80", odd).await;
        assert!(said.starts_with(b"HTTP/1.1 400"), "{odd:?}");
        t.inside("git.nl:22", odd).await;
    }
    assert_eq!(server.got().concat().as_bytes(), ssh);
}

#[tokio::test]
async fn a_large_upload_can_wait_for_go_on() {
    let t = start(&["shop.nl"]).await;
    let server = fake("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Made\r\n\r\nall of it").await;
    t.at("shop.nl", &server);
    let mut s = t.open().await;
    let head = "PUT http://shop.nl/ HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 4\r\n\r\n";
    s.write_all(t.with_login(head).as_bytes()).await.unwrap();
    let mut first = [0; 25];
    s.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"HTTP/1.1 100 Continue\r\n\r\n");
    s.write_all(b"body").await.unwrap();
    let want = "HTTP/1.1 201 Made\r\nConnection: close\r\n\r\nall of it";
    assert_eq!(rest(&mut s).await, want);
}

#[tokio::test]
async fn a_server_that_is_gone_gives_a_clear_answer() {
    let mut t = start(&["gone.nl", "none.nl", "odd.nl"]).await;
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut gone = fake(HI).await;
    gone.port = closed.local_addr().unwrap().port();
    drop(closed);
    t.at("gone.nl", &gone);
    t.at("odd.nl", &fake("SSH-2.0-hello\r\n\r\n").await);
    for url in ["http://gone.nl/", "http://none.nl/", "http://odd.nl/"] {
        let said = t.get(url).await;
        assert!(said.starts_with("HTTP/1.1 502"), "{url}: {said}");
        assert_eq!(t.event().await, What::Open);
        let what = t.event().await;
        assert!(matches!(what, What::Done { error: Some(_), .. }), "{url}");
    }
}

// ---------- the secret

#[tokio::test]
async fn only_this_task_can_use_it() {
    let mut t = start(&["shop.nl"]).await;
    let other = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let get = "GET http://shop.nl/ HTTP/1.1\r\n\r\n";
    let basic = |s: &str| company::base64(format!("savrion:{s}").as_bytes());
    let line = |v: &str| get.replacen("\r\n", &format!("\r\nProxy-Authorization: {v}\r\n"), 1);
    let right = basic(&t.proxy.secret);
    let mut wrong = t.proxy.secret.clone();
    let last = if wrong.ends_with('0') { "1" } else { "0" };
    wrong.replace_range(63.., last);

    // Many programs first try without it, so that's no event.
    assert!(t.raw(get).await.starts_with("HTTP/1.1 407"));
    for bad in [
        other.with_login(get),
        line(&format!("Basic {}", basic(&wrong))),
        line("Basic "),
        line("Basic"),
        line(&format!("Bearer {right}")),
        t.with_login(&t.with_login(get)),
        // The header for the site isn't the one for the proxy.
        line(&format!("Basic eA==\r\nAuthorization: Basic {right}")),
    ] {
        let said = t.raw(&bad).await;
        assert!(said.starts_with("HTTP/1.1 407"), "{bad}");
        assert!(said.contains("\r\nProxy-Authenticate: Basic"));
        assert_eq!(t.refused().await, Why::Secret);
    }
    assert_eq!((server.got().len(), t.lookups()), (0, 0));

    // The right one works, and stays here.
    assert!(t.get("http://shop.nl/").await.ends_with("hi"));
    let got = server.got().concat();
    assert!(!got.contains("Proxy-") && !got.contains(&right), "{got}");
    assert_eq!(t.proxy.secret.len(), 64);
    assert!(t.proxy.url().contains(&t.proxy.secret));
}

// ---------- the list

#[tokio::test]
async fn an_unknown_name_is_refused_without_looking_it_up() {
    let mut t = start(&["shop.nl"]).await;
    for url in [
        "http://my-secret-data.evil.nl/",
        "http://shop.nl:81/",
        "http://a.shop.nl/",
    ] {
        assert!(t.get(url).await.starts_with("HTTP/1.1 403"), "{url}");
        assert_eq!(t.refused().await, Why::NotAllowed);
    }
    assert!(t.connect("evil.nl:443").await.is_err());
    assert_eq!(t.lookups(), 0);
}

#[tokio::test]
async fn asking_waits_for_the_user() {
    let mut t = start_all(&[], Unknown::Ask, None).await;
    let server = fake(HI).await;
    t.at("new.nl", &server);
    let head = t.with_login("GET http://new.nl/ HTTP/1.1\r\n\r\n");
    let (mut a, mut b) = (t.open().await, t.open().await);
    a.write_all(head.as_bytes()).await.unwrap();
    b.write_all(head.as_bytes()).await.unwrap();
    let e = t.events.recv().await.unwrap();
    assert_eq!((e.host.as_str(), e.port, e.what), ("new.nl", 80, What::Ask));
    // Time for the other one to wait too. It isn't asked twice.
    sleep(Duration::from_millis(200)).await;
    assert!(t.events.try_recv().is_err());
    assert_eq!((server.got().len(), t.lookups()), (0, 0));
    t.proxy.allow(Rule::parse("new.nl").unwrap());
    assert!(rest(&mut a).await.ends_with("hi"));
    assert!(rest(&mut b).await.ends_with("hi"));
}

#[tokio::test]
async fn no_and_no_answer_are_both_no() {
    let mut t = start_all(&[], Unknown::Ask, None).await;
    let said = t.get("http://new.nl/").await;
    assert!(said.starts_with("HTTP/1.1 403"), "{said}");
    assert!(said.contains("nobody has answered"), "{said}");
    assert_eq!(t.event().await, What::Ask);
    assert_eq!(t.refused().await, Why::NotAllowed);

    t.proxy.refuse("new.nl", 80);
    let said = t.get("http://new.nl/").await;
    assert!(said.contains("isn't allowed for this task"), "{said}");
    // Not asked again.
    let what = t.event().await;
    assert!(matches!(what, What::Refused { .. }), "{what:?}");
    assert_eq!(t.lookups(), 0);
}

#[tokio::test]
async fn the_list_can_change_while_it_runs() {
    let mut t = start(&["a.nl", "b.nl"]).await;
    let server = fake("").await;
    t.at("a.nl", &server);
    t.at("b.nl", &server);
    let mut a = t.connect("a.nl:443").await.unwrap();
    let mut b = t.connect("b.nl:443").await.unwrap();
    for (s, name) in [(&mut a, "a.nl"), (&mut b, "b.nl")] {
        let mut hello = client_hello(&[name], 9999);
        s.write_all(&hello).await.unwrap();
        s.read_exact(&mut hello).await.unwrap();
    }
    t.proxy
        .set(vec![Rule::parse("b.nl").unwrap()], Unknown::Refuse);
    assert_eq!(rest(&mut a).await, "");
    assert_eq!(t.refused().await, Why::NotAllowed);
    let mut buf = [0; 10];
    b.write_all(b"still here").await.unwrap();
    b.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"still here");
    assert!(t.connect("a.nl:443").await.is_err());

    // Stopping cuts the rest, tells the last of it and closes everything.
    let port = t.proxy.port;
    drop(t.proxy);
    assert_eq!(rest(&mut b).await, "");
    let mut last = None;
    while let Some(e) = t.events.recv().await {
        last = Some(e.what);
    }
    let counted = matches!(last, Some(What::Done { sent: 11.., .. }));
    assert!(counted, "{last:?}");
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
async fn without_an_engine_that_listens_nothing_goes_out() {
    let mut t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    t.events.close();
    assert_eq!(t.get("http://shop.nl/").await, "");
    assert_eq!((server.got().len(), t.lookups()), (0, 0));
}

// ---------- a company proxy

const PASSWORD: &str = "hunter2-very-secret";

async fn behind(company: &Fake) -> Test {
    let url = format!("http://jan:{PASSWORD}@127.0.0.1:{}", company.port);
    let company = Company::parse(&url).unwrap();
    start_all(&["shop.nl", "evil.nl"], Unknown::Refuse, Some(company)).await
}

#[tokio::test]
async fn a_company_proxy_is_the_next_stop() {
    let company = fake(HI).await;
    let mut t = behind(&company).await;
    let login = company::base64(format!("jan:{PASSWORD}").as_bytes());
    assert!(t.get("http://shop.nl/a").await.ends_with("hi"));
    let want = format!(
        "GET http://shop.nl/a HTTP/1.1\r\nHost: shop.nl\r\nProxy-Authorization: Basic {login}\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(company.got(), [want]);

    // What we can see leads inside is still refused.
    t.event().await;
    t.event().await;
    t.leads_to("evil.nl", &[&["10.0.0.1"]]);
    for url in ["http://evil.nl/", "http://10.0.0.1/", "http://other.nl/"] {
        assert!(t.get(url).await.starts_with("HTTP/1.1 403"), "{url}");
    }
    assert_eq!(t.refused().await, Why::Local);
    assert_eq!(company.got().len(), 1);
}

#[tokio::test]
async fn a_tunnel_through_a_company_proxy_has_the_same_checks() {
    let company = fake("HTTP/1.1 200 Fine\r\nX-Inside: 10.1.1.1\r\n\r\n").await;
    let t = behind(&company).await;
    let login = company::base64(format!("jan:{PASSWORD}").as_bytes());
    let asked = |to: &str| {
        format!("CONNECT {to} HTTP/1.1\r\nHost: {to}\r\nProxy-Authorization: Basic {login}\r\n\r\n")
    };
    let hello = client_hello(&["shop.nl"], 9999);
    assert_eq!(t.inside("shop.nl:443", &hello).await, hello);
    let first = &company.got()[0];
    let inside = first.strip_prefix(&asked("shop.nl:443")).unwrap();
    assert!(inside.contains("shop.nl"));

    t.inside("shop.nl:443", &client_hello(&["evil.nl"], 9999))
        .await;
    assert_eq!(company.got()[1], asked("shop.nl:443"));

    // Plain HTTP in the tunnel goes to the site, so without the login of the company.
    t.inside("shop.nl:80", b"GET / HTTP/1.1\r\n\r\n").await;
    let want = "GET / HTTP/1.1\r\nHost: shop.nl\r\nConnection: close\r\n\r\n";
    assert_eq!(company.got()[2], asked("shop.nl:80") + want);
}
