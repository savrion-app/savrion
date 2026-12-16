//! Ways past the proxy that a reviewer found on 15 December.

use super::*;

const PASSWORD: &str = "hunter2-very-secret";

async fn behind(reply: &'static str) -> (Test, Fake) {
    let company = fake(reply).await;
    let url = format!("http://jan:{PASSWORD}@127.0.0.1:{}", company.port);
    let proxy = Company::parse(&url).ok();
    let t = start_all(&["shop.nl", "shop.nl:22"], Unknown::Refuse, proxy).await;
    (t, company)
}

#[tokio::test]
async fn looking_like_ssh_turns_no_check_off() {
    let t = start(&["shop.nl", "shop.nl:22"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let hidden = b"SSH-2.0-x / HTTP/1.1\r\nHost: a\r\n\r\nGET / HTTP/1.1\r\nHost: evil.nl\r\n\r\n";
    // On 22 the server has to speak SSH first, and this one doesn't.
    for port in [80, 443, 22] {
        t.inside(&format!("shop.nl:{port}"), hidden).await;
        assert_eq!(server.got().concat(), "", "{port}");
    }
}

#[tokio::test]
async fn the_company_password_is_in_no_answer() {
    let login = company::base64(format!("jan:{PASSWORD}").as_bytes());
    for reply in [
        "HTTP/1.1 400 {}",
        "HTTP/1.1 404 No\r\nX: 1\r\n\r\n<pre>{}</pre>",
        "HTTP/1.1 407 No\r\nProxy-Authenticate: Basic realm=\"corp-dc01\"\r\n\r\n{}",
        "HTTP/1.1 100 Go on\r\n\r\nHTTP/1.1 503 No\r\n\r\n{}",
    ] {
        let (mut t, company) = behind(reply).await;
        let mut seen = t.get("http://shop.nl/").await;
        let status = &reply[reply.rfind("HTTP/1.1 ").unwrap()..][..12];
        assert!(seen.contains(status), "{seen}");
        seen += &t.connect("shop.nl:443").await.err().unwrap_or_default();
        for method in ["TRACE", "trace", "Trace", "track", "FOO", "get"] {
            let said = t
                .say(&format!("{method} http://shop.nl/ HTTP/1.1\r\n\r\n"))
                .await;
            assert!(said.starts_with("HTTP/1.1 400"), "{method}: {said}");
        }
        assert_eq!(company.got().len(), 2);
        assert!(company.got()[0].contains(&login));
        seen += &format!("{:?}{:?}", t.proxy.env(), t.proxy.shared.company);
        drop(t.proxy);
        while let Some(e) = t.events.recv().await {
            seen += &format!("{e:?}");
        }
        for secret in [&login, "hunter2", "corp-dc01", "pre>"] {
            assert!(!seen.contains(secret), "{seen}");
        }
    }
    // Without a login there is nothing to hide, so the page of the site arrives.
    let company = fake("HTTP/1.1 404 No\r\n\r\nnot here").await;
    let proxy = Company::parse(&format!("127.0.0.1:{}", company.port)).ok();
    let t = start_all(&["shop.nl"], Unknown::Refuse, proxy).await;
    assert!(t.get("http://shop.nl/").await.ends_with("not here"));
}

#[tokio::test]
async fn programs_without_the_secret_hold_no_place() {
    let t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let mut held = Vec::new();
    for i in 0..600 {
        let mut s = t.open().await;
        if i % 2 == 0 {
            let _ = s.write_all(b"GET http://shop.nl/ HTTP/1.1\r\n\r\n").await;
        }
        held.push(s);
    }
    let said = timeout(Duration::from_millis(900), t.get("http://shop.nl/")).await;
    assert!(said.expect("no place").ends_with("hi"));

    // The oldest is pushed out without a word. The newest may wait until its time is over.
    let mut silent = Vec::new();
    for _ in 0..200 {
        silent.push(t.open().await);
    }
    assert_eq!(rest(&mut silent[0]).await, "");
    assert!(rest(&mut silent[199]).await.contains(" 408 "));
}

#[tokio::test]
async fn a_plain_web_socket_leaves_no_open_line() {
    let (t, company) = behind("HTTP/1.1 101 Fine\r\nUpgrade: websocket\r\n\r\n").await;
    let ask = "GET http://shop.nl/ HTTP/1.1\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n";
    let said = t
        .say(&format!("{ask}GET http://10.0.0.1/ HTTP/1.1\r\n\r\n"))
        .await;
    assert!(said.starts_with("HTTP/1.1 502"), "{said}");
    let got = company.got().concat();
    assert!(
        !got.contains("10.0.0.1") && !got.contains("pgrade"),
        "{got}"
    );
}

#[tokio::test]
async fn an_absurd_connection_header_is_refused() {
    let t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    for value in [",".repeat(30_000), "a,".repeat(30)] {
        let head = format!("GET http://shop.nl/ HTTP/1.1\r\nConnection: {value}\r\n\r\n");
        assert!(t.say(&head).await.starts_with("HTTP/1.1 431"));
    }
    assert_eq!(server.got().len(), 0);
}

#[tokio::test]
async fn every_program_finds_the_proxy() {
    let t = start(&[]).await;
    let env = t.proxy.env();
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        for name in [name.to_owned(), name.to_lowercase()] {
            assert!(env.contains(&(name.clone(), t.proxy.url())), "{name}");
        }
    }
}

#[tokio::test]
async fn a_no_wins_from_a_wide_yes() {
    let t = start(&["*.shop.nl"]).await;
    let server = fake(HI).await;
    t.at("a.shop.nl", &server);
    t.at("b.shop.nl", &server);
    let allow = |rule| t.proxy.allow(Rule::parse(rule).unwrap());
    t.proxy.refuse("a.shop.nl", 80);
    for _ in 0..2 {
        assert!(t.get("http://a.shop.nl/").await.contains(" 403 "));
        assert!(t.get("http://b.shop.nl/").await.ends_with("hi"));
        allow("*.shop.nl");
    }
    allow("a.shop.nl");
    assert!(t.get("http://a.shop.nl/").await.ends_with("hi"));
}

#[tokio::test]
async fn a_site_with_ipv6_works_where_that_cannot_be_checked() {
    let t = start(&["shop.nl"]).await;
    t.serves("93.184.216.1", &fake(HI).await);
    t.leads_to("shop.nl", &[&["2606:4700::1111", "93.184.216.1"]]);
    assert!(t.get("http://shop.nl/").await.ends_with("hi"));
}

#[test]
fn wide_rules_for_endings_that_anyone_can_use_are_refused() {
    for rule in [
        "*.co.uk",
        "*.CO.UK.",
        "*.com.au:8443",
        "*.github.io",
        "*.vercel.app",
        "*.amazonaws.com",
        "*.s3.eu-west-1.amazonaws.com",
    ] {
        assert!(Rule::parse(rule).is_err(), "{rule}");
    }
    for rule in [
        "*.shop.co.uk",
        "*.me.github.io",
        "shop.github.io",
        "*.github.com",
    ] {
        assert!(Rule::parse(rule).is_ok(), "{rule}");
    }
}

#[tokio::test]
async fn a_lookup_keeps_its_place_until_it_is_over() {
    // The second time it's the name of the company proxy itself that takes long.
    for company in [None, Company::parse("proxy.corp:80").ok()] {
        let wait = Duration::from_millis(300);
        let t = start_with(&["*.shop.nl", "1.1.1.1"], Unknown::Refuse, company, wait).await;
        *lock(&t.world().slow) = Duration::from_millis(1500);
        let mut all = Vec::new();
        for i in 0..20 {
            let host = match t.proxy.shared.company {
                None => format!("n{i}.shop.nl"),
                Some(_) => "1.1.1.1".into(),
            };
            let mut s = t.open().await;
            let head = t.with_login(&format!("GET http://{host}/ HTTP/1.1\r\n\r\n"));
            s.write_all(head.as_bytes()).await.unwrap();
            all.push(s);
        }
        for s in &mut all {
            assert!(rest(s).await.starts_with("HTTP/1.1 502"));
        }
        assert_eq!(t.world().running.1.load(SeqCst), 8);
    }
}

#[tokio::test]
async fn the_engine_hears_the_part_of_a_name_that_counts() {
    let mut t = start(&[]).await;
    for (host, site) in [
        ("GitHub.com.evil.nl.", "evil.nl"),
        ("github.com", "github.com"),
        ("a.b.shop.co.uk", "shop.co.uk"),
        ("github.com.evil.github.io", "evil.github.io"),
        (
            "b.s3.eu-west-1.amazonaws.com",
            "b.s3.eu-west-1.amazonaws.com",
        ),
        ("xn--pple-43d.com", "xn--pple-43d.com"),
        ("co.uk", "co.uk"),
        ("1.1.1.1", "1.1.1.1"),
    ] {
        assert!(t.connect(&format!("{host}:443")).await.is_err());
        let e = t.events.recv().await.unwrap();
        assert_eq!(e.site, site, "{host}");
        assert!(e.host.ends_with(site));
    }
}
