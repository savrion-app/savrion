//! HTTP/1.1 as small and strict as possible. A request that two programs could read in two ways is refused: that is how
//! a second, hidden request gets along.

use crate::Why;
use crate::flow::{Stop, broken};
use crate::names::{Host, Target, split_port};
use std::io::ErrorKind;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{ReadHalf, WriteHalf};

/// Of everything before the body.
const MAX_HEAD: usize = 32 * 1024;
const MAX_HEADERS: usize = 200;
/// Words in the Connection header. Each other header is compared with all of them.
const MAX_CONNECTION: usize = 20;
const PIECE: usize = 64 * 1024;

/// One side of a connection, with what was read too far.
pub(crate) struct Source<'a> {
    from: ReadHalf<'a>,
    buf: Vec<u8>,
    /// So much of `buf` is used already. Moving the rest each time would be slow with many tiny parts.
    used: usize,
}

/// Why copying ended before its limit.
#[derive(Debug, PartialEq)]
pub(crate) enum End {
    /// The sender is done, in a normal way.
    Done,
    /// The sender is gone.
    From,
    /// The receiver is gone.
    To,
}

impl<'a> Source<'a> {
    pub fn new(from: ReadHalf<'a>, buf: Vec<u8>) -> Self {
        Source { from, buf, used: 0 }
    }

    pub fn unread(&self) -> &[u8] {
        &self.buf[self.used..]
    }

    /// Adds at least one byte. False: the other side is done or gone.
    pub async fn more(&mut self) -> bool {
        self.buf.drain(..self.used);
        self.used = 0;
        self.buf.reserve(2048);
        self.from.read_buf(&mut self.buf).await.is_ok_and(|n| n > 0)
    }

    /// Waits until that's sure, without taking anything.
    pub async fn starts_with(&mut self, word: &[u8]) -> bool {
        while word.starts_with(self.unread()) && self.unread().len() < word.len() {
            if !self.more().await {
                return false;
            }
        }
        self.unread().starts_with(word)
    }

    async fn until(&mut self, end: &[u8], max: usize) -> Result<Vec<u8>, Stop> {
        let mut seen = 0;
        loop {
            let all = self.unread();
            let new = all[seen..].windows(end.len()).position(|w| w == end);
            if let Some(at) = new.map(|at| seen + at).filter(|at| *at <= max) {
                let found = all[..at].to_vec();
                self.used += at + end.len();
                return Ok(found);
            }
            if all.len() >= max + end.len() {
                return Err(Stop::TooLong);
            }
            seen = all.len().saturating_sub(end.len() - 1);
            if !self.more().await {
                return Err(Stop::Gone);
            }
        }
    }

    pub async fn head(&mut self) -> Result<Head, Stop> {
        let head = self.until(b"\r\n\r\n", MAX_HEAD).await?;
        Head::parse(&head)
    }

    /// Copies `limit` bytes. Uses no memory while nothing comes, because most connections are quiet most of the time.
    pub async fn pour(
        &mut self,
        to: &mut WriteHalf<'_>,
        mut limit: u64,
        count: &AtomicU64,
    ) -> Result<(), End> {
        loop {
            let all = self.unread();
            let now = all.len().min(usize::try_from(limit).unwrap_or(usize::MAX));
            to.write_all(&all[..now]).await.map_err(|_| End::To)?;
            count.fetch_add(now as u64, Relaxed);
            limit -= now as u64;
            self.used += now;
            if limit == 0 {
                return Ok(());
            }
            self.used = 0;
            self.buf.clear();
            self.buf.reserve(PIECE);
            loop {
                match self.from.try_read_buf(&mut self.buf) {
                    Ok(0) => return Err(End::Done),
                    Ok(_) => break,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        self.buf = Vec::new();
                        self.from.readable().await.map_err(|_| End::From)?;
                        self.buf.reserve_exact(PIECE);
                    }
                    Err(_) => return Err(End::From),
                }
            }
        }
    }

    /// Reads and forgets, until the sender is done or gone.
    pub async fn drain(&mut self) -> End {
        let mut buf = [0; 1024];
        loop {
            match self.from.read(&mut buf).await {
                Ok(0) => return End::Done,
                Ok(_) => {}
                Err(_) => return End::From,
            }
        }
    }
}

/// The first line and the headers.
pub(crate) struct Head {
    first: String,
    headers: Vec<(String, Vec<u8>)>,
}

/// How long a body is.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Body {
    None,
    Length(u64),
    Chunked,
}

impl Head {
    fn parse(bytes: &[u8]) -> Result<Head, Stop> {
        let no = || broken("the headers aren't written as they should be");
        // A lone line break, zero or other control character is read differently by different programs.
        let mut lines = bytes.split(|b| *b == b'\n').peekable();
        let mut clean = Vec::new();
        while let Some(line) = lines.next() {
            let line = match lines.peek() {
                Some(_) => line.strip_suffix(b"\r").ok_or_else(no)?,
                None => line,
            };
            if line.iter().any(|b| b.is_ascii_control() && *b != b'\t') {
                return Err(no());
            }
            clean.push(line);
        }
        let first = String::from_utf8_lossy(clean[0]).into_owned();
        if clean.len() > MAX_HEADERS {
            return Err(Stop::TooLong);
        }
        let mut headers = Vec::new();
        for line in &clean[1..] {
            let colon = line.iter().position(|b| *b == b':').ok_or_else(no)?;
            let (name, value) = (&line[..colon], line[colon + 1..].trim_ascii());
            // Also refuses a space before the colon and a line that goes on from the one above.
            let fine = |b: &u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(b);
            if name.is_empty() || !name.iter().all(fine) {
                return Err(no());
            }
            headers.push((String::from_utf8_lossy(name).into_owned(), value.to_vec()));
        }
        let head = Head { first, headers };
        if head.connection().nth(MAX_CONNECTION).is_some() {
            return Err(Stop::TooLong);
        }
        Ok(head)
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a [u8]> {
        let same = move |(n, _): &&(String, Vec<u8>)| n.eq_ignore_ascii_case(name);
        self.headers.iter().filter(same).map(|(_, v)| &v[..])
    }

    /// The value of a header that may be there only once.
    pub fn one<'a>(&'a self, name: &'a str) -> Result<Option<&'a [u8]>, Stop> {
        let mut all = self.all(name);
        match (all.next(), all.next()) {
            (found, None) => Ok(found),
            _ => Err(broken(&format!("there is more than one {name} header"))),
        }
    }

    pub fn body(&self) -> Result<Body, Stop> {
        let length = self.one("Content-Length")?;
        let coding = self.one("Transfer-Encoding")?;
        let body = match (length, coding) {
            (None, None) => Some(Body::None),
            (None, Some(c)) if c.eq_ignore_ascii_case(b"chunked") => Some(Body::Chunked),
            (Some(l), None) => number(l, 10).map(Body::Length),
            _ => None,
        };
        body.ok_or_else(|| broken("the length of the body isn't clear"))
    }

    /// Names of headers that are only for this one connection.
    fn connection(&self) -> impl Iterator<Item = &[u8]> {
        self.all("Connection")
            .flat_map(|v| v.split(|b| *b == b','))
            .map(<[u8]>::trim_ascii)
    }

    /// The headers that go on to the other side. Those about this one connection stay here, and the caller writes its
    /// own `Host` and length.
    fn write(&self, to: &mut Vec<u8>, skip: &[&str]) {
        const HERE: [&str; 10] = [
            "Connection",
            "Keep-Alive",
            "Max-Forwards",
            "Proxy-Authenticate",
            "Proxy-Authorization",
            "Proxy-Authentication-Info",
            "Proxy-Connection",
            "TE",
            "Trailer",
            "Upgrade",
        ];
        for (name, value) in &self.headers {
            let is = |h: &&str| h.eq_ignore_ascii_case(name);
            let named = |w: &[u8]| w.eq_ignore_ascii_case(name.as_bytes());
            if !HERE.iter().any(is) && !skip.iter().any(is) && !self.connection().any(named) {
                to.extend([name.as_bytes(), b": ", value, b"\r\n"].concat());
            }
        }
    }
}

/// `from_str_radix` alone also takes "+5".
fn number(digits: &[u8], base: u32) -> Option<u64> {
    let digits = std::str::from_utf8(digits).ok()?;
    let plain = digits.chars().all(|c| c.is_digit(base));
    plain.then(|| u64::from_str_radix(digits, base).ok())?
}

pub(crate) struct Request {
    pub method: String,
    uri: String,
    pub head: Head,
}

impl Request {
    pub fn new(head: Head) -> Result<Request, Stop> {
        // A list of what is known: "trace" in small letters, for one, makes some servers send all headers back.
        const METHODS: [&str; 8] = [
            "CONNECT", "DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT",
        ];
        let parts: Vec<_> = head.first.split(' ').collect();
        let [method, uri, "HTTP/1.1"] = parts[..] else {
            return Err(broken("the first line isn't HTTP/1.1"));
        };
        if !METHODS.contains(&method) {
            return Err(broken("this method isn't allowed here"));
        }
        if uri.is_empty() || !uri.bytes().all(|b| b.is_ascii_graphic() && b != b'#') {
            return Err(broken("the address has characters that don't belong there"));
        }
        Ok(Request {
            method: method.to_owned(),
            uri: uri.to_owned(),
            head,
        })
    }

    /// Where it wants to go, and the path there. Nothing is looked up yet. Call `check` after it.
    ///
    /// `tunnel`: the place it's already connected to, for a request inside CONNECT.
    pub fn target(&self, tunnel: Option<&Target>) -> Result<(Target, &str), Stop> {
        let no = |why| match why {
            Why::Local => Stop::No(why, "that is a name on this computer or its network".into()),
            _ => broken("the address isn't written as it should be"),
        };
        if self.method == "CONNECT" {
            return Ok((Target::parse(&self.uri, None).map_err(no)?, ""));
        }
        let scheme = self.uri.get(..7);
        match tunnel {
            _ if scheme.is_some_and(|s| s.eq_ignore_ascii_case("http://")) => {
                let rest = &self.uri[7..];
                let end = rest.find(['/', '?']).unwrap_or(rest.len());
                let target = Target::parse(&rest[..end], Some(80)).map_err(no)?;
                Ok((target, &rest[end..]))
            }
            Some(t) if self.uri.starts_with('/') => Ok((t.clone(), &self.uri)),
            _ => Err(broken("only http:// and CONNECT go through here")),
        }
    }

    /// Everything that can be refused without asking or looking up anything.
    pub fn check(&self, target: &Target, tunnel: Option<&Target>) -> Result<(), Stop> {
        let connect = self.method == "CONNECT";
        let body = self.head.body()?;
        if connect && (tunnel.is_some() || body != Body::None) {
            return Err(broken("CONNECT stands alone"));
        }
        if tunnel.is_some_and(|t| t != target) {
            let text = format!("the connection was made for another name than {target}");
            return Err(Stop::No(Why::OtherName, text));
        }
        self.same_host(target, if connect { None } else { Some(80) })
    }

    /// The Host header, if there is one, has to name the same place. Many servers look only at that one.
    fn same_host(&self, target: &Target, port: Option<u16>) -> Result<(), Stop> {
        let Some(host) = self.head.one("Host")? else {
            return Ok(());
        };
        let same = std::str::from_utf8(host)
            .ok()
            .and_then(|h| split_port(h).ok())
            .is_some_and(|(name, own)| {
                Host::parse(name).as_ref() == Ok(&target.host)
                    && own.or(port).is_none_or(|p| p == target.port)
            });
        if same {
            return Ok(());
        }
        let text = format!("the Host header is for another place than {target}");
        Err(Stop::No(Why::OtherName, text))
    }

    /// The request as the server gets it. `company`: the login line of the company proxy that gets it first.
    pub fn write(&self, target: &Target, path: &str, body: Body, company: Option<&str>) -> Vec<u8> {
        let slash = if path.starts_with('/') { "" } else { "/" };
        let host = match target.port {
            80 => target.host.to_string(),
            _ => target.to_string(),
        };
        let start = company.map_or(String::new(), |_| format!("http://{host}"));
        let login = company.unwrap_or("");
        let length = match body {
            Body::None => String::new(),
            Body::Length(n) => format!("Content-Length: {n}\r\n"),
            Body::Chunked => "Transfer-Encoding: chunked\r\n".into(),
        };
        // One request for each connection: then a second one can't be hidden behind it.
        let mut out = format!(
            "{} {start}{slash}{path} HTTP/1.1\r\nHost: {host}\r\n{login}{length}Connection: close\r\n",
            self.method
        )
        .into_bytes();
        self.head
            .write(&mut out, &["Host", "Content-Length", "Transfer-Encoding"]);
        out.extend(b"\r\n");
        out
    }
}

pub(crate) enum BodyEnd {
    Cut(End),
    Broken(Stop),
}

impl From<Stop> for BodyEnd {
    fn from(stop: Stop) -> BodyEnd {
        match stop {
            Stop::Gone => BodyEnd::Cut(End::From),
            other => BodyEnd::Broken(other),
        }
    }
}

/// Sends the body on. Chunks are read and written again, so the server gets one clear form.
pub(crate) async fn send_body(
    from: &mut Source<'_>,
    to: &mut WriteHalf<'_>,
    body: Body,
    count: &AtomicU64,
) -> Result<(), BodyEnd> {
    match body {
        Body::None => return Ok(()),
        Body::Length(n) => return from.pour(to, n, count).await.map_err(BodyEnd::Cut),
        Body::Chunked => {}
    }
    let cut = |_| BodyEnd::Cut(End::To);
    let bad = || broken("a chunk of the body isn't written as it should be");
    loop {
        let line = from.until(b"\r\n", 1024).await?;
        let size = line.split(|b| *b == b';').next().unwrap_or(&[]);
        let odd = |b: &u8| b.is_ascii_control() && *b != b'\t';
        let size = number(size.trim_ascii_end(), 16).filter(|_| !line.iter().any(odd));
        let size = size.ok_or_else(bad)?;
        if size == 0 {
            break;
        }
        let start = format!("{size:x}\r\n");
        to.write_all(start.as_bytes()).await.map_err(cut)?;
        from.pour(to, size, count).await.map_err(BodyEnd::Cut)?;
        if !from.until(b"\r\n", 0).await?.is_empty() {
            return Err(bad().into());
        }
        to.write_all(b"\r\n").await.map_err(cut)?;
    }
    // Headers after the body are dropped.
    while !from.until(b"\r\n", 1024).await?.is_empty() {}
    to.write_all(b"0\r\n\r\n").await.map_err(cut)
}

pub(crate) struct Response {
    pub status: u16,
    head: Head,
}

impl Response {
    pub async fn read(from: &mut Source<'_>) -> Result<Response, Stop> {
        let no = || Stop::Failed("the server gave an answer that isn't HTTP/1".into());
        let head = from.head().await.map_err(|_| no())?;
        let line = head.first.as_bytes();
        let rest = line
            .strip_prefix(b"HTTP/1.1 ")
            .or(line.strip_prefix(b"HTTP/1.0 "));
        let (status, after) = rest.and_then(|r| r.split_at_checked(3)).ok_or_else(no)?;
        let status = number(status, 10).filter(|s| *s >= 100);
        let status = status.filter(|_| after.first().is_none_or(|b| *b == b' '));
        Ok(Response {
            status: status.ok_or_else(no)? as u16,
            head,
        })
    }

    /// As the client gets it. All of it goes to one client that asked one thing, so the length may be unclear here:
    /// the end of the connection is then the end of the body.
    pub fn write(&self) -> Vec<u8> {
        let close = match self.status {
            ..200 => "",
            _ => "Connection: close\r\n",
        };
        let mut out = format!("{}\r\n{close}", self.head.first).into_bytes();
        self.head.write(&mut out, &[]);
        out.extend(b"\r\n");
        out
    }

    /// How many bytes follow. Nothing known: until the server is done.
    pub fn length(&self, method: &str) -> u64 {
        if method == "HEAD" || self.status == 204 || self.status == 304 {
            return 0;
        }
        match self.head.body() {
            Ok(Body::Length(n)) => n,
            _ => u64::MAX,
        }
    }
}
