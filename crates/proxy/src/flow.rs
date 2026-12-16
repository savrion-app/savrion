//! One connection, from the first byte to the last event.

use crate::company::Company;
use crate::http::{self, BodyEnd, End, Head, Request, Response, Source};
use crate::names::{self, Host, Target};
use crate::tls::{Hello, Reader};
use crate::{Event, List, Times, What, Why, lock};
use std::collections::HashSet;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::WriteHalf;
use tokio::sync::{Semaphore, SemaphorePermit, mpsc, oneshot, watch};
use tokio::time::{Instant, timeout, timeout_at};

/// Connections of the task at the same time. More of them wait at the door.
const PLACES: usize = 512;
/// Lookups at the same time. Each one holds a thread that the whole engine shares.
const LOOKUPS: usize = 8;
/// Questions that wait for the user. An agent can't bury someone in them.
const QUESTIONS: usize = 20;

pub(crate) struct Shared {
    /// What a client with the right secret sends.
    login: String,
    events: mpsc::Sender<Event>,
    pub company: Option<Company>,
    times: Times,
    /// What the user was asked and didn't answer yet.
    pub asked: Mutex<HashSet<Target>>,
    places: Semaphore,
    lookups: Arc<Semaphore>,
    #[cfg(test)]
    pub world: crate::tests::World,
}

/// Why a connection ends early. The text is for the agent, so it tells nothing about the network behind us.
#[derive(Debug)]
pub(crate) enum Stop {
    No(Why, String),
    /// Our side or the server.
    Failed(String),
    /// An answer from 400 up that may come from the company proxy.
    Status(u16),
    TooLong,
    Slow,
    /// Without or with the wrong secret.
    Login {
        wrong: bool,
    },
    /// The client is gone, or the proxy stopped.
    Gone,
}

pub(crate) fn broken(text: &str) -> Stop {
    Stop::No(Why::Broken, text.into())
}

/// What we know of one connection.
struct Log {
    id: u64,
    target: OnceLock<Target>,
    sent: AtomicU64,
    received: AtomicU64,
    opened: AtomicBool,
    /// The client still waits for a first answer in HTTP.
    waits: AtomicBool,
}

impl Shared {
    pub fn new(
        login: String,
        events: mpsc::Sender<Event>,
        company: Option<Company>,
        times: Times,
    ) -> Shared {
        Shared {
            login,
            events,
            company,
            times,
            asked: Mutex::default(),
            places: Semaphore::new(PLACES),
            lookups: Arc::new(Semaphore::new(LOOKUPS)),
            #[cfg(test)]
            world: Default::default(),
        }
    }

    /// `out` ends when this one has to leave the door for newer ones. With the secret and a place it's safe from that.
    pub async fn serve(
        &self,
        mut client: TcpStream,
        id: u64,
        list: watch::Receiver<List>,
        mut out: oneshot::Receiver<()>,
    ) {
        let log = Log {
            id,
            target: OnceLock::new(),
            sent: AtomicU64::new(0),
            received: AtomicU64::new(0),
            opened: AtomicBool::new(false),
            waits: AtomicBool::new(true),
        };
        // Small pieces go on at once.
        let _ = client.set_nodelay(true);
        let entered = tokio::select! {
            entered = self.enter(&mut client) => entered,
            _ = &mut out => return,
        };
        match entered {
            Ok((head, rest, _place)) => {
                drop(out);
                let end = self.run(&mut client, head, rest, &log, list).await;
                self.leave(client, &log, end).await;
            }
            Err(stop) => tokio::select! {
                _ = self.leave(client, &log, Err(stop)) => {}
                _ = out => {}
            },
        }
    }

    /// Only for a client with the secret: its request, what it sent after that, and a place.
    async fn enter(
        &self,
        client: &mut TcpStream,
    ) -> Result<(Head, Vec<u8>, SemaphorePermit<'_>), Stop> {
        let mut from = Source::new(client.split().0, Vec::new());
        let head = timeout(self.times.login, from.head()).await;
        let head = head.map_err(|_| Stop::Slow)??;
        let given = head.one("Proxy-Authorization");
        let given = given.map_err(|_| Stop::Login { wrong: true })?;
        let right = given
            .ok_or(Stop::Login { wrong: false })?
            .split_at_checked(6)
            .filter(|(kind, _)| kind.eq_ignore_ascii_case(b"Basic "))
            .is_some_and(|(_, secret)| same(secret.trim_ascii(), self.login.as_bytes()));
        if !right {
            return Err(Stop::Login { wrong: true });
        }
        let place = self.places.acquire().await.map_err(|_| Stop::Gone)?;
        Ok((head, from.unread().to_vec(), place))
    }

    /// Tells the engine and the client how it ended.
    async fn leave(&self, mut client: TcpStream, log: &Log, end: Result<(), Stop>) {
        let (sent, received) = (log.sent.load(Relaxed), log.received.load(Relaxed));
        let refused = |why| What::Refused {
            why,
            sent,
            received,
        };
        let done = |error: Option<String>| What::Done {
            sent,
            received,
            error,
        };
        let what = match &end {
            Err(Stop::No(why, _)) => Some(refused(*why)),
            Err(Stop::Login { wrong: true }) => Some(refused(Why::Secret)),
            _ if !log.opened.load(Relaxed) => None,
            Err(Stop::Failed(text)) => Some(done(Some(text.clone()))),
            Err(Stop::Status(n)) => Some(done(Some(format!(
                "the company proxy, or the site behind it, said no ({n})"
            )))),
            Err(Stop::Slow) => Some(done(Some("the agent sent nothing for too long".into()))),
            Err(Stop::TooLong) => Some(done(Some("the agent sent too long headers".into()))),
            Ok(()) | Err(Stop::Login { .. } | Stop::Gone) => Some(done(None)),
        };
        if let Some(what) = what {
            let _ = self.tell(log, what).await;
        }
        let last = match end {
            Err(stop) if log.waits.load(Relaxed) => refusal(stop),
            _ => Vec::new(),
        };
        // Closing at once could throw away bytes the client didn't read yet.
        let _ = timeout(Duration::from_secs(2), async {
            client.write_all(&last).await?;
            client.shutdown().await?;
            while client.read(&mut [0; 1024]).await? > 0 {}
            io::Result::Ok(())
        })
        .await;
    }

    /// Nothing happens without the engine knowing it.
    async fn tell(&self, log: &Log, what: What) -> Result<(), Stop> {
        let (host, site, port) = match log.target.get() {
            Some(t) => (t.host.to_string(), t.host.site(), t.port),
            None => Default::default(),
        };
        let event = Event {
            at: SystemTime::now(),
            id: log.id,
            host,
            site,
            port,
            what,
        };
        self.events.send(event).await.map_err(|_| Stop::Gone)
    }

    async fn run(
        &self,
        client: &mut TcpStream,
        head: Head,
        rest: Vec<u8>,
        log: &Log,
        list: watch::Receiver<List>,
    ) -> Result<(), Stop> {
        let (from, mut to) = client.split();
        let mut from = Source::new(from, rest);
        let request = Request::new(head)?;
        let (target, path) = request.target(None)?;
        let _ = log.target.set(target.clone());
        request.check(&target, None)?;

        self.allowed(&target, log, list.clone()).await?;
        tokio::select! {
            biased;
            stop = taken_off(&target, list) => Err(stop),
            end = self.go(&mut from, &mut to, &request, &target, path, log) => end,
        }
    }

    /// Waits for the user if that's needed. The name isn't looked up before this: a lookup alone can already carry a
    /// secret out, in the name itself.
    async fn allowed(
        &self,
        target: &Target,
        log: &Log,
        mut list: watch::Receiver<List>,
    ) -> Result<(), Stop> {
        let no = |text: &str| Err(Stop::No(Why::NotAllowed, text.into()));
        // Asking about it would be of no use.
        if let Host::Ip(ip) = target.host
            && !names::public(ip)
        {
            return Err(local());
        }
        let until = Instant::now() + self.times.answer;
        loop {
            let new = {
                // Held until the question is noted, so an answer can't come in between and get lost.
                let list = list.borrow_and_update();
                match list.says(target) {
                    Some(true) => return Ok(()),
                    Some(false) => return no("it isn't allowed for this task"),
                    None => {}
                }
                let mut asked = lock(&self.asked);
                if !asked.contains(target) && asked.len() >= QUESTIONS {
                    return no("too many questions about other sites are waiting already");
                }
                asked.insert(target.clone())
            };
            if new {
                self.tell(log, What::Ask).await?;
            }
            match timeout_at(until, list.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return Err(Stop::Gone),
                Err(_) => return no("nobody has answered yet if it's allowed. Try again later"),
            }
        }
    }

    async fn go<'s>(
        &self,
        from: &mut Source<'s>,
        to: &mut WriteHalf<'s>,
        request: &Request,
        target: &Target,
        path: &str,
        log: &Log,
    ) -> Result<(), Stop> {
        log.opened.store(true, Relaxed);
        self.tell(log, What::Open).await?;
        let addresses = self.addresses(target).await?;
        let mut server = timeout(self.times.connect, self.connect(addresses))
            .await
            .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
            .map_err(|e| Stop::Failed(format!("no connection: {}", e.kind())))?;
        let _ = server.set_nodelay(true);
        let (answer, ask) = server.split();
        let mut way = Way {
            from,
            to,
            answer: Source::new(answer, Vec::new()),
            ask,
            log,
            times: self.times,
        };

        if request.method != "CONNECT" {
            let login = self.company.as_ref().map(|c| c.login.as_str());
            return way.exchange(request, target, path, login).await;
        }
        if let Some(company) = &self.company {
            way.tunnel(company, target).await?;
        }
        log.waits.store(false, Relaxed);
        let yes = b"HTTP/1.1 200 Connection established\r\n\r\n";
        way.to.write_all(yes).await.map_err(|_| Stop::Gone)?;

        // What is in the tunnel? Nothing goes to the server until we know.
        let inside = timeout(self.times.head, look(way.from, target)).await;
        match inside.map_err(|_| Stop::Slow)? {
            Ok(Inside::Tls) => way.both().await,
            Ok(Inside::Ssh) => {
                // The other side has to speak SSH before it gets a single byte. So it isn't a web server.
                let first = timeout(self.times.head, way.answer.starts_with(b"SSH-")).await;
                if !first.is_ok_and(|same| same) {
                    return Err(Stop::Failed("the server doesn't speak SSH".into()));
                }
                way.both().await
            }
            Ok(Inside::Http) => {
                // Some programs use CONNECT for plain http:// too. The same rules count for those.
                log.waits.store(true, Relaxed);
                let head = timeout(self.times.head, way.from.head()).await;
                let request = Request::new(head.map_err(|_| Stop::Slow)??)?;
                let (inner, path) = request.target(Some(target))?;
                request.check(&inner, Some(target))?;
                way.exchange(&request, target, path, None).await
            }
            Err(stop) => {
                if matches!(stop, Stop::No(..)) {
                    // TLS for "I don't know that name", so programs show more than a broken connection.
                    let _ = way.to.write_all(&[21, 3, 3, 0, 2, 2, 112]).await;
                }
                Err(stop)
            }
        }
    }

    /// Looks a name up once and checks everything that comes back. Only these addresses are connected to, so a name
    /// that changes a moment later ("DNS rebinding") doesn't help.
    async fn addresses(&self, target: &Target) -> Result<Vec<SocketAddr>, Stop> {
        let mut found = match &target.host {
            Host::Ip(ip) => vec![SocketAddr::new(*ip, target.port)],
            Host::Name(name) => {
                // In many companies only the proxy can look up names, and asking anyone else takes long.
                let wait = self.times.connect / if self.company.is_some() { 5 } else { 1 };
                // The dot keeps Windows from trying the name with the company's own domain behind it.
                let found = timeout(wait, self.lookup(format!("{name}."), target.port));
                match found.await {
                    Ok(Ok(found)) if !found.is_empty() => found,
                    _ if self.company.is_some() => return Ok(Vec::new()),
                    _ => return Err(Stop::Failed("the name can't be found".into())),
                }
            }
        };
        // One local address makes all of them suspect.
        if found.iter().any(|a| !names::public(a.ip())) {
            return Err(local());
        }
        found.retain(|a| !names::nearby(*a));
        if found.is_empty() {
            return Err(local());
        }
        // IPv6 is broken in more places, and finding that out takes long.
        found.sort_by_key(SocketAddr::is_ipv6);
        Ok(found)
    }

    /// The system can't stop a lookup. So it keeps its place until it's really over, also when nobody waits anymore.
    async fn lookup(&self, name: String, port: u16) -> io::Result<Vec<SocketAddr>> {
        let place = self.lookups.clone().acquire_owned().await;
        #[cfg(test)]
        let found = self.world.lookup(&name, port);
        #[cfg(not(test))]
        let found = async move { Ok(tokio::net::lookup_host((name, port)).await?.collect()) };
        let work = tokio::spawn(async move {
            let found = found.await;
            drop(place);
            found
        });
        work.await?
    }

    async fn connect(&self, mut addresses: Vec<SocketAddr>) -> io::Result<TcpStream> {
        if let Some(c) = &self.company {
            addresses = self.lookup(c.host.clone(), c.port).await?;
        }
        #[cfg(test)]
        let addresses = self.world.real(addresses);
        let mut last = io::ErrorKind::NotFound.into();
        for address in addresses {
            // One silent address shouldn't use up all the time.
            match timeout(self.times.connect / 3, TcpStream::connect(address)).await {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(e)) => last = e,
                Err(_) => last = io::ErrorKind::TimedOut.into(),
            }
        }
        Err(last)
    }
}

/// Both sides of a connection that is open.
struct Way<'a, 's> {
    from: &'a mut Source<'s>,
    to: &'a mut WriteHalf<'s>,
    answer: Source<'a>,
    ask: WriteHalf<'a>,
    log: &'a Log,
    times: Times,
}

impl Way<'_, '_> {
    /// Asks the company proxy for a tunnel. Of its answer only yes or no goes further.
    async fn tunnel(&mut self, company: &Company, target: &Target) -> Result<(), Stop> {
        let login = &company.login;
        let head = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n{login}\r\n");
        let response = timeout(self.times.head, async {
            let sent = self.ask.write_all(head.as_bytes()).await;
            sent.map_err(|_| Stop::Gone)?;
            Response::read(&mut self.answer).await
        });
        match response.await {
            Ok(Ok(r)) if (200..300).contains(&r.status) => Ok(()),
            Ok(Ok(r)) => Err(Stop::Failed(format!(
                "the company proxy refused it (HTTP/1.1 {})",
                r.status
            ))),
            _ => Err(Stop::Failed("the company proxy gave no answer".into())),
        }
    }

    /// One request and its answer. `company`: the login line for the company proxy that gets this request.
    async fn exchange(
        &mut self,
        request: &Request,
        target: &Target,
        path: &str,
        company: Option<&str>,
    ) -> Result<(), Stop> {
        let body = request.head.body()?;
        let head = request.write(target, path, body, company);
        let sent = self.ask.write_all(&head).await;
        sent.map_err(|_| Stop::Failed("the server hung up".into()))?;
        self.log.sent.fetch_add(head.len() as u64, Relaxed);

        let up = async {
            match http::send_body(self.from, &mut self.ask, body, &self.log.sent).await {
                Ok(()) | Err(BodyEnd::Cut(End::To)) => {}
                Err(BodyEnd::Broken(stop)) => return Err(stop),
                // Half a body. Breaking off shows the server that it isn't whole.
                Err(BodyEnd::Cut(_)) => return Err(Stop::Gone),
            }
            // What comes after the request is never sent on.
            match self.from.drain().await {
                End::From => Err(Stop::Gone),
                _ => Ok(()),
            }
        };
        let secret = company.is_some_and(|login| !login.is_empty());
        let received = &self.log.received;
        let down = async {
            let length = loop {
                let response = Response::read(&mut self.answer).await?;
                match response.status {
                    101 => return Err(Stop::Failed("the server switched by itself".into())),
                    // An error page can show the whole request, with the password in it.
                    400.. if secret => return Err(Stop::Status(response.status)),
                    // Below that is "Go on, send the body" and the like. The real answer still comes.
                    200.. => self.log.waits.store(false, Relaxed),
                    _ => {}
                }
                let bytes = response.write();
                self.to.write_all(&bytes).await.map_err(|_| Stop::Gone)?;
                received.fetch_add(bytes.len() as u64, Relaxed);
                if response.status >= 200 {
                    break response.length(&request.method);
                }
            };
            body_end(self.answer.pour(self.to, length, received).await)
        };
        until_both(up, down, self.log, self.times.rest).await
    }

    /// Copies both ways without looking, and only counts.
    async fn both(&mut self) -> Result<(), Stop> {
        let up = async {
            let end = self.from.pour(&mut self.ask, u64::MAX, &self.log.sent);
            if end.await == Err(End::From) {
                return Err(Stop::Gone);
            }
            let _ = self.ask.shutdown().await;
            Ok(())
        };
        let down = async {
            let received = &self.log.received;
            body_end(self.answer.pour(self.to, u64::MAX, received).await)
        };
        until_both(up, down, self.log, self.times.rest).await
    }
}

/// The server decides when it's over. Once the client is done, the server has to keep sending something.
async fn until_both(
    up: impl Future<Output = Result<(), Stop>>,
    down: impl Future<Output = Result<(), Stop>>,
    log: &Log,
    rest: Duration,
) -> Result<(), Stop> {
    let mut down = pin!(down);
    tokio::select! {
        biased;
        end = &mut down => return end,
        end = up => end?,
    }
    loop {
        let before = log.received.load(Relaxed);
        if let Ok(end) = timeout(rest, &mut down).await {
            return end;
        }
        if before == log.received.load(Relaxed) {
            return Ok(());
        }
    }
}

/// Ends when a name that was allowed isn't anymore, or when the proxy stops.
async fn taken_off(target: &Target, mut list: watch::Receiver<List>) -> Stop {
    loop {
        if list.borrow_and_update().says(target) != Some(true) {
            return Stop::No(Why::NotAllowed, "it isn't allowed anymore".into());
        }
        if list.changed().await.is_err() {
            return Stop::Gone;
        }
    }
}

enum Inside {
    Http,
    /// With the right name.
    Tls,
    /// What comes after its first word can't be checked.
    Ssh,
}

/// Looks at the first bytes in a tunnel without taking them. Port 22 is only for SSH, and SSH only for port 22.
async fn look(from: &mut Source<'_>, target: &Target) -> Result<Inside, Stop> {
    if target.port == 22 {
        let ssh = from.starts_with(b"SSH-").await;
        return ssh
            .then_some(Inside::Ssh)
            .ok_or_else(|| broken("port 22 is only for SSH"));
    }
    let mut tls = Reader::default();
    loop {
        match from.unread().first() {
            None => {}
            Some(22) => match tls.read(from.unread()) {
                Hello::More => {}
                Hello::Broken => return Err(broken("the start of the TLS connection is odd")),
                Hello::Name(name) => {
                    let same = match &name {
                        Some(name) => Host::parse(name).as_ref() == Ok(&target.host),
                        // Without a name, a large host shows any of its sites. Every normal program sends one.
                        None => matches!(target.host, Host::Ip(_)),
                    };
                    if same {
                        return Ok(Inside::Tls);
                    }
                    let text = format!("the TLS connection asks for another name than {target}");
                    return Err(Stop::No(Why::OtherName, text));
                }
            },
            // The HTTP side refuses everything that isn't HTTP, so nothing unknown passes.
            Some(_) => return Ok(Inside::Http),
        }
        if !from.more().await {
            return Err(Stop::Gone);
        }
    }
}

fn body_end(end: Result<(), End>) -> Result<(), Stop> {
    match end {
        Ok(()) | Err(End::Done) => Ok(()),
        Err(End::From) => Err(Stop::Failed("the server broke off".into())),
        Err(End::To) => Err(Stop::Gone),
    }
}

fn local() -> Stop {
    let text = "it leads to this computer or its own network. Agents can't go there";
    Stop::No(Why::Local, text.into())
}

/// Takes as long for a nearly right secret as for a wrong one.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

fn refusal(stop: Stop) -> Vec<u8> {
    let (status, text) = match stop {
        Stop::No(Why::Broken, text) => ("400 Bad Request", text),
        Stop::No(_, text) => ("403 Forbidden", text),
        Stop::Failed(text) => ("502 Bad Gateway", text),
        Stop::Status(n) => (
            &*format!("{n} Refused"),
            "the company proxy, or the site behind it, said no".into(),
        ),
        Stop::TooLong => (
            "431 Request Header Fields Too Large",
            "the headers are too long".into(),
        ),
        Stop::Slow => ("408 Request Timeout", "nothing came for too long".into()),
        Stop::Login { .. } => (
            "407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"Savrion\"",
            "this proxy belongs to one task".into(),
        ),
        Stop::Gone => return Vec::new(),
    };
    let text = format!("Savrion didn't let this through: {text}.\n");
    let length = text.len();
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{text}"
    )
    .into_bytes()
}
