//! Only servers on this computer, no internet.
//!
//! The check of addresses is the real one: a test server gets a public address here, and only the very last step, the
//! connection itself, goes to 127.0.0.1 instead.

mod attacks;
mod review;
mod speed;
mod works;

use super::*;
use crate::tls::tests::client_hello;
use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::Receiver;
use tokio::time::{Instant, timeout};

#[derive(Default)]
pub(crate) struct World {
    /// What each next lookup of a name gives. The last one stays.
    names: Mutex<HashMap<String, Vec<Vec<IpAddr>>>>,
    /// Public address to real port.
    servers: Mutex<HashMap<IpAddr, u16>>,
    lookups: Mutex<Vec<String>>,
    /// How long each lookup takes, how many run now and how many at most.
    slow: Mutex<Duration>,
    running: Arc<(AtomicUsize, AtomicUsize)>,
}

impl World {
    pub fn lookup(
        &self,
        name: &str,
        port: u16,
    ) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + use<> {
        let found = self.answer(name, port);
        let (slow, running) = (*lock(&self.slow), self.running.clone());
        async move {
            let now = running.0.fetch_add(1, SeqCst) + 1;
            running.1.fetch_max(now, SeqCst);
            // Windows makes even an empty sleep 15 ms long.
            if !slow.is_zero() {
                sleep(slow).await;
            }
            running.0.fetch_sub(1, SeqCst);
            found
        }
    }

    fn answer(&self, name: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        if let Ok(ip) = name.parse::<IpAddr>() {
            return Ok(vec![(ip, port).into()]);
        }
        lock(&self.lookups).push(name.into());
        let mut names = lock(&self.names);
        let found = names.get_mut(name.trim_end_matches('.'));
        let found = found.ok_or(io::ErrorKind::NotFound)?;
        let now = match found.len() {
            1 => found[0].clone(),
            _ => found.remove(0),
        };
        Ok(now.iter().map(|ip| (*ip, port).into()).collect())
    }

    /// A company proxy really is at its address.
    pub fn real(&self, addresses: Vec<SocketAddr>) -> Vec<SocketAddr> {
        let servers = lock(&self.servers);
        let real = |a: &SocketAddr| match servers.get(&a.ip()) {
            Some(port) => Some((Ipv4Addr::LOCALHOST, *port).into()),
            None => a.ip().is_loopback().then_some(*a),
        };
        addresses.iter().filter_map(real).collect()
    }
}

/// A server that remembers what it got, one text for each connection.
struct Fake {
    port: u16,
    got: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn got(&self) -> Vec<String> {
        lock(&self.got).clone()
    }
}

/// Answers `reply` once the headers and all chunks are in, with the request for `{}`, and hangs up. Without a reply, or
/// after one without a body, it sends everything back. SSH speaks first.
async fn fake(reply: &'static str) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let got: Arc<Mutex<Vec<String>>> = Arc::default();
    let all = got.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = listener.accept().await {
            let at = {
                let mut all = lock(&all);
                all.push(String::new());
                all.len() - 1
            };
            tokio::spawn(serve(s, reply, all.clone(), at));
        }
    });
    Fake { port, got }
}

async fn serve(mut s: TcpStream, reply: &'static str, all: Arc<Mutex<Vec<String>>>, at: usize) {
    let mut buf = [0; 4096];
    let mut echo = reply.is_empty() || reply.starts_with("SSH-");
    if echo {
        let _ = s.write_all(reply.as_bytes()).await;
    }
    while let Ok(n @ 1..) = s.read(&mut buf).await {
        let so_far = {
            let mine = &mut lock(&all)[at];
            *mine += &String::from_utf8_lossy(&buf[..n]);
            mine.clone()
        };
        let chunked = so_far.contains("Transfer-Encoding: chunked");
        if echo {
            let _ = s.write_all(&buf[..n]).await;
        } else if so_far.contains("\r\n\r\n") && (!chunked || so_far.ends_with("\r\n0\r\n\r\n")) {
            let reply = reply.replace("{}", &so_far);
            let _ = s.write_all(reply.as_bytes()).await;
            echo = reply.ends_with("\r\n\r\n") && !reply.contains(&so_far);
            if !echo {
                let _ = s.shutdown().await;
            }
        }
    }
}

const HI: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi";

struct Test {
    proxy: Proxy,
    events: Receiver<Event>,
}

async fn start_all(rules: &[&str], unknown: Unknown, company: Option<Company>) -> Test {
    let connect = Duration::from_secs(5);
    start_with(rules, unknown, company, connect).await
}

async fn start_with(
    rules: &[&str],
    unknown: Unknown,
    company: Option<Company>,
    connect: Duration,
) -> Test {
    let rules = rules.iter().map(|r| Rule::parse(r).unwrap()).collect();
    let times = Times {
        login: Duration::from_secs(1),
        head: Duration::from_secs(1),
        connect,
        answer: Duration::from_secs(1),
        rest: Duration::from_secs(1),
    };
    let started = Proxy::start_with(rules, unknown, |login, events| {
        Shared::new(login, events, company, times)
    });
    let (proxy, events) = started.await.unwrap();
    Test { proxy, events }
}

async fn start(rules: &[&str]) -> Test {
    start_all(rules, Unknown::Refuse, None).await
}

impl Test {
    fn world(&self) -> &World {
        &self.proxy.shared.world
    }

    /// Behind this public address is this server.
    fn serves(&self, ip: &str, server: &Fake) {
        lock(&self.world().servers).insert(ip.parse().unwrap(), server.port);
    }

    fn leads_to(&self, name: &str, answers: &[&[&str]]) {
        let read = |a: &&[&str]| a.iter().map(|ip| ip.parse().unwrap()).collect();
        let answers = answers.iter().map(read).collect();
        lock(&self.world().names).insert(name.into(), answers);
    }

    /// Both together, with an address of its own.
    fn at(&self, name: &str, server: &Fake) {
        let ip = format!("93.184.216.{}", lock(&self.world().servers).len() + 1);
        self.serves(&ip, server);
        self.leads_to(name, &[&[&ip]]);
    }

    fn lookups(&self) -> usize {
        lock(&self.world().lookups).len()
    }

    async fn open(&self) -> TcpStream {
        let to = ("127.0.0.1", self.proxy.port);
        TcpStream::connect(to).await.unwrap()
    }

    /// Adds the secret after the first line.
    fn with_login(&self, text: &str) -> String {
        let login = company::base64(format!("savrion:{}", self.proxy.secret).as_bytes());
        let line = format!("\r\nProxy-Authorization: Basic {login}\r\n");
        text.replacen("\r\n", &line, 1)
    }

    /// Sends it all at once with the secret, and gives everything that comes back.
    async fn say(&self, text: &str) -> String {
        self.raw(&self.with_login(text)).await
    }

    async fn raw(&self, text: &str) -> String {
        let mut s = self.open().await;
        let _ = s.write_all(text.as_bytes()).await;
        rest(&mut s).await
    }

    async fn get(&self, url: &str) -> String {
        self.say(&format!("GET {url} HTTP/1.1\r\n\r\n")).await
    }

    /// An open tunnel, or the refusal.
    async fn connect(&self, to: &str) -> Result<TcpStream, String> {
        let yes = b"HTTP/1.1 200 Connection established\r\n\r\n";
        let mut s = self.open().await;
        let head = self.with_login(&format!("CONNECT {to} HTTP/1.1\r\nHost: {to}\r\n\r\n"));
        s.write_all(head.as_bytes()).await.unwrap();
        let mut start = [0; 39];
        s.read_exact(&mut start).await.unwrap();
        if &start == yes {
            return Ok(s);
        }
        Err(String::from_utf8_lossy(&start).into_owned() + &rest(&mut s).await)
    }

    /// Connects, sends this into the tunnel and gives what comes back.
    async fn inside(&self, to: &str, bytes: &[u8]) -> Vec<u8> {
        let s = self.connect(to).await.unwrap();
        let (mut from, mut to) = s.into_split();
        let bytes = bytes.to_vec();
        let send = tokio::spawn(async move {
            let _ = to.write_all(&bytes).await;
            let _ = to.shutdown().await;
        });
        let mut out = Vec::new();
        let _ = from.read_to_end(&mut out).await;
        send.await.unwrap();
        out
    }

    async fn event(&mut self) -> What {
        let e = timeout(Duration::from_secs(10), self.events.recv()).await;
        e.unwrap().unwrap().what
    }

    async fn refused(&mut self) -> Why {
        loop {
            match self.event().await {
                What::Refused { why, .. } => return why,
                What::Done { .. } => panic!("it wasn't refused"),
                _ => {}
            }
        }
    }
}

async fn rest(s: &mut TcpStream) -> String {
    let mut out = Vec::new();
    let end = timeout(Duration::from_secs(10), s.read_to_end(&mut out)).await;
    let _ = end.expect("the proxy never hung up");
    String::from_utf8_lossy(&out).into_owned()
}
