//! Every attack we know of.

use super::*;

// ---------- this computer and its network

const INSIDE: [&str; 14] = [
    "127.0.0.1",
    "0.0.0.0",
    "10.0.0.7",
    "192.168.1.1",
    "172.20.0.1",
    "169.254.169.254",
    "100.64.1.1",
    "::1",
    "::",
    "::ffff:127.0.0.1",
    "::ffff:7f00:1",
    "fe80::1",
    "fd12::1",
    "64:ff9b::7f00:1",
];

#[tokio::test]
async fn local_addresses_are_refused_at_once() {
    let mut t = start_all(&[], Unknown::Ask, None).await;
    let local = |e| matches!(e, What::Refused { why, .. } if why == Why::Local);
    for ip in INSIDE {
        let host = match ip.contains(':') {
            true => format!("[{ip}]"),
            false => ip.into(),
        };
        let said = t.get(&format!("http://{host}/")).await;
        assert!(said.starts_with("HTTP/1.1 403"), "{ip}: {said}");
        // The user isn't even asked.
        assert!(local(t.event().await), "{ip}");
        assert!(t.connect(&format!("{host}:443")).await.is_err(), "{ip}");
        assert!(local(t.event().await), "{ip}");
    }
    for name in [
        "localhost",
        "LOCALHOST.",
        "x.localhost",
        "router",
        "nas.local",
    ] {
        let said = t.get(&format!("http://{name}/")).await;
        assert!(said.starts_with("HTTP/1.1 403"), "{name}: {said}");
    }
    assert_eq!(t.lookups(), 0);
}

#[tokio::test]
async fn an_allowed_name_that_leads_inside_is_refused() {
    let mut t = start(&["evil.nl"]).await;
    for ip in INSIDE {
        // Also when a good address stands next to it.
        for found in [&[ip][..], &["93.184.216.34", ip]] {
            t.leads_to("evil.nl", &[found]);
            let said = t.get("http://evil.nl/").await;
            assert!(said.starts_with("HTTP/1.1 403"), "{ip}: {said}");
            assert!(!said.contains(ip), "tells about the network: {said}");
            assert_eq!(t.refused().await, Why::Local, "{ip}");
            assert!(t.connect("evil.nl:443").await.is_err(), "{ip}");
            assert_eq!(t.refused().await, Why::Local, "{ip}");
        }
    }
}

#[tokio::test]
async fn the_address_of_this_computer_is_refused() {
    // Whatever address it has now. Without a network there is nothing to check.
    let s = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    if s.connect("93.184.216.34:9").is_ok() {
        let mut own = s.local_addr().unwrap();
        own.set_port(9);
        assert!(names::nearby(own));
    }
}

#[tokio::test]
async fn a_name_is_looked_up_once_and_that_address_is_used() {
    let t = start(&["evil.nl"]).await;
    let (first, second) = (fake(HI).await, fake(HI).await);
    t.serves("93.184.216.1", &first);
    t.serves("127.0.0.1", &second);
    t.leads_to("evil.nl", &[&["93.184.216.1"], &["127.0.0.1"]]);
    assert!(t.get("http://evil.nl/").await.ends_with("hi"));
    assert_eq!((t.lookups(), first.got().len()), (1, 1));
    // The next connection looks again, and is refused then.
    let said = t.get("http://evil.nl/").await;
    assert!(said.starts_with("HTTP/1.1 403"), "{said}");
    assert_eq!(second.got().len(), 0);
}

#[tokio::test]
async fn the_ports_of_the_engine_cannot_be_reached() {
    let t = start(&[]).await;
    let other = start(&["shop.nl"]).await;
    t.leads_to("evil.nl", &[&["127.0.0.1"]]);
    for port in [t.proxy.port, other.proxy.port] {
        t.proxy
            .allow(Rule::parse(&format!("evil.nl:{port}")).unwrap());
        for host in [
            "127.0.0.1",
            "localhost",
            "[::1]",
            "[::ffff:127.0.0.1]",
            "127.1",
            "2130706433",
            "evil.nl",
        ] {
            let said = t.connect(&format!("{host}:{port}")).await.unwrap_err();
            assert!(said.starts_with("HTTP/1.1 40"), "{host}: {said}");
            let said = t.get(&format!("http://{host}:{port}/")).await;
            assert!(said.starts_with("HTTP/1.1 40"), "{host}: {said}");
        }
    }
}

#[tokio::test]
async fn the_real_lookup_is_checked_too() {
    // The only name that every computer knows without internet.
    let found = tokio::net::lookup_host(("localhost.", 80)).await.unwrap();
    let found: Vec<_> = found.collect();
    assert!(!found.is_empty());
    assert!(found.iter().all(|a| !names::public(a.ip())));
}

// ---------- names written in odd ways

#[tokio::test]
async fn odd_names_and_numbers_are_refused() {
    let t = start_all(&["shop.nl", "*.shop.nl"], Unknown::Ask, None).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    for host in [
        "2130706433",
        "0x7f000001",
        "0x7f.1",
        "127.1",
        "0177.0.0.1",
        "127.0.0.1.",
        "127.0.0.0x1",
        "sh\u{43e}p.nl",
        "\u{ff53}hop.nl",
        "shop\u{3002}nl",
        "shop.nl..",
        ".shop.nl",
        "a..shop.nl",
        "shop%2enl",
        "x@shop.nl",
        "shop.nl\\@evil.nl",
        "shop.nl:80:80",
        "shop.nl:",
        "shop.nl:080",
        "shop.nl:+80",
        "shop.nl:99999",
        "shop.nl\t",
        "[::1%25eth0]",
        "[::1",
        "[shop.nl]",
        "",
        "*.shop.nl",
    ] {
        let said = t.get(&format!("http://{host}/")).await;
        assert!(said.starts_with("HTTP/1.1 40"), "{host}: {said}");
        let said = t.say(&format!("CONNECT {host}:443 HTTP/1.1\r\n\r\n")).await;
        assert!(said.starts_with("HTTP/1.1 40"), "{host}: {said}");
    }
    assert_eq!((server.got().len(), t.lookups()), (0, 0));
    for good in ["shop.nl", "SHOP.nl", "shop.nl.", "shop.nl:80"] {
        let said = t.get(&format!("http://{good}/")).await;
        assert!(said.ends_with("hi"), "{good}: {said}");
    }
    // The server always gets the one normal form.
    let normal = |g: &String| g.contains("\r\nHost: shop.nl\r\n");
    assert!(server.got().iter().all(normal));
}

// ---------- requests with two meanings

#[tokio::test]
async fn another_host_header_is_refused() {
    let mut t = start(&["shop.nl", "shop.nl:8080"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    for hosts in [
        "Host: evil.nl",
        "Host: shop.nl.evil.nl",
        "Host: shop.nl:81",
        "Host: shop.nl\r\nHost: evil.nl",
        "Host: shop.nl\r\nhost: shop.nl",
        "Host:",
        "Host: shop.nl, evil.nl",
        "Host: shop.nl evil.nl",
        "Host: shop.nl@evil.nl",
        "Host: http://shop.nl",
    ] {
        for line in ["GET http://shop.nl/", "CONNECT shop.nl:80"] {
            let said = t.say(&format!("{line} HTTP/1.1\r\n{hosts}\r\n\r\n")).await;
            assert!(said.starts_with("HTTP/1.1 40"), "{hosts}: {said}");
            let why = t.refused().await;
            assert!(matches!(why, Why::OtherName | Why::Broken), "{hosts}");
        }
        // In a tunnel too.
        for line in ["GET /", "GET http://evil.nl/"] {
            let inner = format!("{line} HTTP/1.1\r\n{hosts}\r\n\r\n");
            let said = t.inside("shop.nl:80", inner.as_bytes()).await;
            assert!(said.starts_with(b"HTTP/1.1 40"), "{hosts}");
            t.refused().await;
        }
    }
    // Another port is another place.
    let inner = b"GET / HTTP/1.1\r\nHost: shop.nl\r\n\r\n";
    let said = t.inside("shop.nl:8080", inner).await;
    assert!(said.starts_with(b"HTTP/1.1 403"));
    assert_eq!(server.got().concat(), "");

    let inner = b"GET /x HTTP/1.1\r\nHost: Shop.nl:80\r\n\r\n";
    assert!(t.inside("shop.nl:80", inner).await.ends_with(b"hi"));
    let want = "GET /x HTTP/1.1\r\nHost: shop.nl\r\nConnection: close\r\n\r\n";
    assert_eq!(server.got().concat(), want);
}

#[tokio::test]
async fn requests_that_can_be_read_in_two_ways_are_refused() {
    let mut t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let hidden = "0\r\n\r\nGET /hidden HTTP/1.1\r\nHost: evil.nl\r\n\r\n";
    for headers in [
        "Content-Length: 5\r\nTransfer-Encoding: chunked",
        "Transfer-Encoding: chunked\r\nContent-Length: 5",
        "Content-Length: 5\r\nContent-Length: 6",
        "Content-Length: 5\r\nContent-Length: 5",
        "Content-Length: 5, 5",
        "Content-Length: +5",
        "Content-Length: -5",
        "Content-Length: 0x5",
        "Content-Length: 5 5",
        "Content-Length:",
        "Content-Length: 99999999999999999999999",
        "Transfer-Encoding: chunked, identity",
        "Transfer-Encoding: gzip, chunked",
        "Transfer-Encoding: xchunked",
        "Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked",
        "Transfer-Encoding: \"chunked\"",
        "Transfer-Encoding:\u{b}chunked",
        "Transfer-Encoding : chunked",
        "Transfer-Encoding\t: chunked",
        " Transfer-Encoding: chunked",
        "X: 1\r\n Transfer-Encoding: chunked",
        "X: 1\nTransfer-Encoding: chunked",
        "X: 1\rTransfer-Encoding: chunked",
        "X: 1\r\r\nTransfer-Encoding: chunked",
        "X: 1\0",
        "X",
        ": 1",
        "X\u{e9}: 1",
    ] {
        let head = format!("POST http://shop.nl/ HTTP/1.1\r\n{headers}\r\n\r\n");
        let said = t.say(&format!("{head}{hidden}")).await;
        assert!(said.starts_with("HTTP/1.1 400"), "{headers:?}: {said}");
    }
    let login = t.with_login("\r\n");
    for line in [
        "GET  http://shop.nl/ HTTP/1.1",
        "GET http://shop.nl/ HTTP/1.1 ",
        "GET http://shop.nl/",
        "GET http://shop.nl/a b HTTP/1.1",
        "GET http://shop.nl/ HTTP/2.0",
        "GET http://shop.nl/ HTTP/1.2",
        "GET http://shop.nl/ HTTP/1.0",
        "GET http://shop.nl/ http/1.1",
        "GET\thttp://shop.nl/\tHTTP/1.1",
        "GET / HTTP/1.1",
        "GET https://shop.nl/ HTTP/1.1",
        "GET ftp://shop.nl/ HTTP/1.1",
        "GET //shop.nl/ HTTP/1.1",
        "GET shop.nl:80 HTTP/1.1",
        "GET http:/shop.nl/ HTTP/1.1",
        "GET http://shop.nl#@evil.nl/ HTTP/1.1",
        "G\u{e9}T http://shop.nl/ HTTP/1.1",
        "OPTIONS * HTTP/1.1",
        "TRACE http://shop.nl/ HTTP/1.1",
        "CONNECT shop.nl HTTP/1.1",
        "CONNECT http://shop.nl:443/ HTTP/1.1",
        "\r\nGET http://shop.nl/ HTTP/1.1",
    ] {
        let said = t.raw(&format!("{line}{login}\r\n")).await;
        assert!(said.starts_with("HTTP/1.1 400"), "{line:?}: {said}");
    }
    let head = "CONNECT shop.nl:443 HTTP/1.1\r\nContent-Length: 5\r\n\r\n";
    let said = t.say(&format!("{head}hello")).await;
    assert!(said.starts_with("HTTP/1.1 400"), "{said}");
    assert_eq!((server.got().len(), t.lookups()), (0, 0));
    assert_eq!(t.refused().await, Why::Broken);
}

#[tokio::test]
async fn nothing_hides_in_or_behind_a_body() {
    let t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let hidden = "GET /hidden HTTP/1.1\r\nHost: evil.nl\r\n\r\n";
    let head = "POST http://shop.nl/ HTTP/1.1\r\n";
    let chunked = format!("{head}Transfer-Encoding: Chunked\r\n\r\n");

    // A second request behind the first one, with and without a body.
    t.say(&format!("{head}\r\n{hidden}")).await;
    t.say(&format!("{head}Content-Length: 2\r\n\r\nab{hidden}"))
        .await;
    let body = "002;x=1\r\nab\r\n0\r\nX-Last: 1\r\n\r\n";
    t.say(&format!("{chunked}{body}{hidden}")).await;
    let got = server.got();
    assert_eq!(got.len(), 3);
    assert!(got[1].ends_with("\r\n\r\nab"));
    // The server gets its own, clean chunks.
    let clean = "chunked\r\nConnection: close\r\n\r\n2\r\nab\r\n0\r\n\r\n";
    assert!(got[2].ends_with(clean), "{}", got[2]);

    // The same when every byte comes alone.
    let mut s = t.open().await;
    for b in t.with_login(&format!("{chunked}{body}")).bytes() {
        s.write_all(&[b]).await.unwrap();
        tokio::task::yield_now().await;
    }
    assert!(rest(&mut s).await.ends_with("hi"));
    sleep(Duration::from_millis(100)).await;
    assert!(server.got()[3].ends_with(clean), "{}", server.got()[3]);

    for body in [
        "2\nab\r\n0\r\n\r\n",
        "2;\nab\r\n0\r\n\r\n",
        "0x2\r\nab\r\n0\r\n\r\n",
        "+2\r\nab\r\n0\r\n\r\n",
        " 2\r\nab\r\n0\r\n\r\n",
        "\r\nab\r\n0\r\n\r\n",
        "2\r\nabc\r\n0\r\n\r\n",
        "2\r\nab\n0\r\n\r\n",
        "10000000000000002\r\nab\r\n0\r\n\r\n",
        "-1\r\nab\r\n0\r\n\r\n",
    ] {
        t.say(&format!("{chunked}{body}{hidden}")).await;
    }
    sleep(Duration::from_millis(100)).await;
    let got = server.got().concat();
    assert!(!got.contains("hidden") && !got.contains("evil"), "{got}");
}

#[tokio::test]
async fn very_long_headers_are_refused() {
    let t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let long = "a".repeat(40_000);
    let many = "a: b\r\n".repeat(300);
    for head in [
        format!("GET http://shop.nl/{long} HTTP/1.1\r\n\r\n"),
        format!("GET http://shop.nl/ HTTP/1.1\r\nX: {long}\r\n\r\n"),
        format!("GET http://shop.nl/ HTTP/1.1\r\n{many}\r\n"),
    ] {
        let said = t.say(&head).await;
        assert!(said.starts_with("HTTP/1.1 431"), "{said}");
    }
    // Without an end at all.
    let mut s = t.open().await;
    let endless = async { while s.write_all(long.as_bytes()).await.is_ok() {} };
    let cut = timeout(Duration::from_secs(8), endless).await;
    assert!(cut.is_ok(), "it never hung up");
    assert_eq!(server.got().len(), 0);

    let fine = "b".repeat(20_000);
    let head = format!("GET http://shop.nl/ HTTP/1.1\r\nCookie: {fine}\r\n\r\n");
    assert!(t.say(&head).await.ends_with("hi"));
    assert!(server.got()[0].contains(&fine));
}

#[tokio::test]
async fn slow_clients_are_cut_and_stop_nobody_else() {
    let t = start(&["shop.nl"]).await;
    let server = fake(HI).await;
    t.at("shop.nl", &server);
    let mut slow = Vec::new();
    for i in 0..60 {
        let mut s = t.open().await;
        let begin = match i % 3 {
            0 => String::new(),
            1 => "GET http://shop.nl/ HT".into(),
            _ => t.with_login("CONNECT shop.nl:443 HTTP/1.1\r\n\r\n"),
        };
        s.write_all(begin.as_bytes()).await.unwrap();
        slow.push(s);
    }
    assert!(t.get("http://shop.nl/").await.ends_with("hi"));

    // One byte now and then doesn't help: the time counts for all of it together.
    let mut drip = t.open().await;
    let begin = Instant::now();
    let mut cut = false;
    for b in t.with_login("GET http://shop.nl/ HTTP/1.1\r\n\r\n").bytes() {
        if drip.write_all(&[b]).await.is_err() {
            cut = true;
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(cut, "it waited {:?}", begin.elapsed());
    for mut s in slow {
        let end = rest(&mut s).await;
        let fine = end.contains("408 Request Timeout") || end.ends_with("established\r\n\r\n");
        assert!(fine, "{end}");
    }
}

#[tokio::test]
async fn an_agent_cannot_bury_the_user_in_questions() {
    let mut t = start_all(&[], Unknown::Ask, None).await;
    let mut all = Vec::new();
    for i in 0..50 {
        let mut s = t.open().await;
        let head = t.with_login(&format!("GET http://n{i}.nl/ HTTP/1.1\r\n\r\n"));
        s.write_all(head.as_bytes()).await.unwrap();
        all.push(s);
    }
    let (mut asked, mut refused) = (0, 0);
    while refused < 50 {
        match t.event().await {
            What::Ask => asked += 1,
            _ => refused += 1,
        }
    }
    assert_eq!(asked, 20);
}

// ---------- TLS

#[tokio::test]
async fn another_tls_name_is_refused_before_anything_is_sent() {
    let mut t = start(&["shop.nl", "*.shop.nl", "1.1.1.1"]).await;
    let server = fake("").await;
    t.at("shop.nl", &server);
    t.serves("1.1.1.1", &server);
    let hello = client_hello;
    let alert = [21, 3, 3, 0, 2, 2, 112];
    for (why, bytes) in [
        (Why::OtherName, hello(&["evil.nl"], 9999)),
        (Why::OtherName, hello(&["evil.nl"], 7)),
        (Why::OtherName, hello(&["a.shop.nl"], 9999)),
        (Why::OtherName, hello(&["127.0.0.1"], 9999)),
        (Why::OtherName, hello(&[], 9999)),
        (Why::Broken, hello(&["shop.nl", "evil.nl"], 9999)),
        (Why::Broken, vec![22, 3, 1, 0, 0]),
    ] {
        assert_eq!(t.inside("shop.nl:443", &bytes).await, alert, "{why:?}");
        assert_eq!(t.event().await, What::Open);
        let nothing = What::Refused {
            why,
            sent: 0,
            received: 0,
        };
        assert_eq!(t.event().await, nothing);
    }
    assert_eq!(server.got().concat(), "");
    // A number has no name, so there a connection without one is right.
    let named = t.inside("1.1.1.1:443", &hello(&["shop.nl"], 9999)).await;
    assert_eq!(named, alert);
    let plain = hello(&[], 9999);
    assert_eq!(t.inside("1.1.1.1:443", &plain).await, plain);
}
