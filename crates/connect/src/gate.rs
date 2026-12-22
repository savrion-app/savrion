//! OpenRouter for an agent, without its key. The agent gets an address on this computer and a password for one chat. The gate
//! checks both, puts the real key in, and passes only what a model needs on to openrouter.ai.
//!
//! Another program or a website finds a port and nothing more: without the password there is no answer, and a request that
//! comes from a page is refused even with it.

use crate::pictures::amount;
use crate::{Line, web};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Duration, timeout};

/// A chat with many pictures in it.
const MOST: usize = 128 << 20;
const HEAD: usize = 64 << 10;
/// Somebody who says nothing doesn't keep the door open.
const PATIENCE: Duration = Duration::from_secs(20);

/// What the engine knows and decides.
pub trait Rules: Send + Sync + 'static {
    /// The key, or why this can't go now: the connection is gone, or the limit of the user is reached. It can take a moment.
    fn line(&self) -> Result<Line, String>;
    /// What an answer cost, in US dollars. None: it can have cost something, and nobody said how much.
    fn spent(&self, usd: Option<f64>);
}

type Known = Arc<Mutex<HashSet<String>>>;

pub struct Gate {
    port: u16,
    known: Known,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The way in for one chat. It's closed when this is dropped.
pub struct Pass {
    /// Such as `http://127.0.0.1:50000`, without a `/` at the end.
    pub address: String,
    pub word: String,
    known: Known,
}

impl std::fmt::Debug for Pass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pass")
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.remove(&self.word);
    }
}

/// 32 signs that nobody can guess.
fn word() -> std::io::Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    let hex = bytes.iter().map(|b| format!("{b:02x}"));
    Ok(format!("savrion-{}", hex.collect::<String>()))
}

impl Gate {
    pub async fn open(rules: Arc<dyn Rules>) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let known = Known::default();
        let all = known.clone();
        let task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let (rules, known) = (rules.clone(), all.clone());
                        tokio::spawn(async move { serve(stream, port, &rules, &known).await });
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
        });
        Ok(Self { port, known, task })
    }

    pub fn pass(&self) -> std::io::Result<Pass> {
        let word = word()?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.insert(word.clone());
        drop(known);
        let address = format!("http://127.0.0.1:{}", self.port);
        Ok(Pass {
            address,
            word,
            known: self.known.clone(),
        })
    }
}

/// What a model needs. Not `/key` or `/credits`: those say something about the user's account.
fn passes(method: &str, path: &str) -> bool {
    match method {
        "POST" => matches!(path, "/api/v1/chat/completions" | "/api/v1/responses"),
        "GET" => path == "/api/v1/models",
        _ => false,
    }
}

struct Asked {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
}

impl Asked {
    fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(k, _)| k == name);
        found.map(|(_, v)| v.as_str())
    }
}

async fn serve(mut stream: TcpStream, port: u16, rules: &Arc<dyn Rules>, known: &Known) {
    let mut got = vec![];
    let Ok(Some(asked)) = timeout(PATIENCE, head(&mut stream, &mut got)).await else {
        return;
    };
    // Judged before the rest is read, so a stranger can't fill the memory.
    let host = asked.header("host").unwrap_or_default();
    let here = host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}");
    let from_page = asked.header("origin").is_some() || asked.header("sec-fetch-site").is_some();
    let word = asked
        .header("authorization")
        .and_then(|v| v.strip_prefix("Bearer "));
    let knows = |w: &str| {
        known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(w)
    };
    if !here || from_page || !word.is_some_and(knows) {
        return no(
            &mut stream,
            "401 Unauthorized",
            "This address is only for an agent in Savrion.",
        )
        .await;
    }
    if !passes(&asked.method, &asked.path) {
        return no(
            &mut stream,
            "404 Not Found",
            "Savrion only passes on what a model needs.",
        )
        .await;
    }
    let Some(body) = body(&mut stream, &asked, got).await else {
        return no(
            &mut stream,
            "400 Bad Request",
            "Savrion couldn't read this.",
        )
        .await;
    };
    let of = rules.clone();
    let line = tokio::task::spawn_blocking(move || of.line()).await;
    let line = match line.unwrap_or_else(|_| Err("Something in Savrion broke.".into())) {
        Ok(line) => line,
        // Agents don't try this one again by themselves.
        Err(why) => return no(&mut stream, "402 Payment Required", &why).await,
    };
    let mut ask = line.ask(&asked.path);
    ask.accept = match asked.header("accept") {
        Some(a) if a.contains("event-stream") => "text/event-stream",
        _ => "*/*",
    };
    ask.body = (asked.method == "POST").then_some(body);
    // A model can think for minutes. The agent decides how long that is fine.
    ask.patience = None;
    let (mut read, mut write) = stream.split();
    let talk = pass_on(ask, &line, rules, &mut write);
    // The agent stopped: then the request ends too.
    let gone = async {
        let mut one = [0; 64];
        while matches!(read.read(&mut one).await, Ok(1..)) {}
    };
    tokio::select! {
        () = talk => {}
        () = gone => {}
    }
}

async fn pass_on(
    ask: web::Ask<'_>,
    line: &Line,
    rules: &Arc<dyn Rules>,
    to: &mut (impl AsyncWriteExt + Unpin),
) {
    // From here on it can cost something, also when the agent hangs up before there is an answer.
    let mut bill = Bill {
        costs: Costs::new(false),
        owed: ask.body.is_some(),
        rules,
    };
    let mut answer = match web::open(ask).await {
        Ok(a) => a,
        Err(e) => {
            // A connection that broke later can have been an answer that was paid for.
            bill.owed &= matches!(e, web::Fail::Broken | web::Fail::Slow | web::Fail::TooLarge);
            return no(
                to,
                "502 Bad Gateway",
                &crate::Trouble::from(e).say(line.service),
            )
            .await;
        }
    };
    let kind = answer.header("content-type").unwrap_or("application/json");
    let kind: String = kind
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .collect();
    let again = answer
        .header("retry-after")
        .filter(|v| v.bytes().all(|b| b.is_ascii_digit()));
    let again = again
        .map(|v| format!("Retry-After: {v}\r\n"))
        .unwrap_or_default();
    bill.costs = Costs::new(kind.contains("event-stream"));
    // A no costs nothing.
    bill.owed &= answer.status == 200;
    let head = format!(
        "HTTP/1.1 {} Answer\r\nContent-Type: {kind}\r\nCache-Control: no-store\r\n{again}Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
        answer.status
    );
    let mut open = to.write_all(head.as_bytes()).await.is_ok();
    let whole = loop {
        match answer.next().await {
            Ok(Some(part)) => {
                bill.costs.add(&part);
                let size = format!("{:x}\r\n", part.len());
                let sent = async {
                    to.write_all(size.as_bytes()).await?;
                    to.write_all(&part).await?;
                    to.write_all(b"\r\n").await?;
                    to.flush().await
                };
                open = open && sent.await.is_ok();
                if !open {
                    break false;
                }
            }
            Ok(None) => break true,
            Err(_) => break false,
        }
    };
    drop(bill);
    // Without this end the agent sees that it broke off.
    if whole {
        let _ = to.write_all(b"0\r\n\r\n").await;
        let _ = to.shutdown().await;
    }
}

async fn no(to: &mut (impl AsyncWriteExt + Unpin), status: &str, why: &str) {
    let code = status[..3].parse::<u16>().unwrap_or(400);
    let body = json!({ "error": { "message": why, "code": code } }).to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = to.write_all((head + &body).as_bytes()).await;
    let _ = to.shutdown().await;
}

/// The first line and the headers. What came after them stays in `got`.
async fn head(stream: &mut TcpStream, got: &mut Vec<u8>) -> Option<Asked> {
    let mut part = [0; 8192];
    let end = loop {
        if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        if got.len() > HEAD {
            return None;
        }
        match stream.read(&mut part).await {
            Ok(n @ 1..) => got.extend_from_slice(&part[..n]),
            _ => return None,
        }
    };
    let text = String::from_utf8(got[..end].to_vec()).ok()?;
    got.drain(..end + 4);
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?);
    let headers = lines.map(|l| {
        l.split_once(':')
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
    });
    let headers = headers.collect::<Option<Vec<_>>>()?;
    // Two of these can mean something else to whoever reads the next one.
    let once = |n: &str| headers.iter().filter(|(k, _)| k == n).count() <= 1;
    if ![
        "host",
        "authorization",
        "content-length",
        "transfer-encoding",
    ]
    .into_iter()
    .all(once)
    {
        return None;
    }
    let path = path.split('?').next()?.to_string();
    Some(Asked {
        method,
        path,
        headers,
    })
}

async fn body(stream: &mut TcpStream, asked: &Asked, mut got: Vec<u8>) -> Option<Vec<u8>> {
    let mut part = vec![0; 1 << 16];
    let mut more = async |got: &mut Vec<u8>| match stream.read(&mut part).await {
        Ok(n @ 1..) if got.len() < MOST + HEAD => {
            got.extend_from_slice(&part[..n]);
            Some(())
        }
        _ => None,
    };
    match (
        asked.header("transfer-encoding"),
        asked.header("content-length"),
    ) {
        (None, None) => Some(vec![]),
        (None, Some(n)) => {
            let n = n.parse::<usize>().ok().filter(|n| *n <= MOST)?;
            while got.len() < n {
                more(&mut got).await?;
            }
            got.truncate(n);
            Some(got)
        }
        (Some("chunked"), None) => {
            let (mut all, mut at) = (vec![], 0);
            loop {
                let line = loop {
                    match got[at..].windows(2).position(|w| w == b"\r\n") {
                        Some(end) => break at + end,
                        None => more(&mut got).await?,
                    }
                };
                let size = std::str::from_utf8(&got[at..line]).ok()?;
                let size = usize::from_str_radix(size.split(';').next()?.trim(), 16).ok()?;
                at = line + 2;
                if size == 0 {
                    return Some(all);
                }
                if size > MOST || all.len() + size > MOST {
                    return None;
                }
                while got.len() < at + size + 2 {
                    more(&mut got).await?;
                }
                all.extend_from_slice(&got[at..at + size]);
                got.drain(..at + size + 2);
                at = 0;
            }
        }
        _ => None,
    }
}

/// Tells what one request cost when it goes away, and so once. An agent can hang up right after the last event, which has the price,
/// and then the request is dropped before it comes to an end of its own.
struct Bill<'a> {
    costs: Costs,
    /// The service can want money for it, also when it says no price.
    owed: bool,
    rules: &'a Arc<dyn Rules>,
}

impl Drop for Bill<'_> {
    fn drop(&mut self) {
        let usd = self.costs.done();
        if usd.is_some() || self.owed {
            self.rules.spent(usd);
        }
    }
}

/// Reads along what an answer cost: `usage.cost`, at its end.
struct Costs {
    lines: bool,
    text: Vec<u8>,
    usd: Option<f64>,
}

impl Costs {
    const KEEPS: usize = 8 << 20;

    fn new(lines: bool) -> Self {
        Self {
            lines,
            text: vec![],
            usd: None,
        }
    }

    fn add(&mut self, part: &[u8]) {
        if self.text.len() + part.len() > Self::KEEPS {
            self.text.clear();
        }
        self.text.extend_from_slice(part);
        while self.lines
            && let Some(end) = self.text.iter().position(|b| *b == b'\n')
        {
            let line: Vec<u8> = self.text.drain(..=end).collect();
            self.line(&line);
        }
    }

    fn line(&mut self, line: &[u8]) {
        if let Some(json) = line.strip_prefix(b"data:")
            && json.windows(7).any(|w| w == b"\"usage\"")
        {
            self.read(json);
        }
    }

    fn read(&mut self, json: &[u8]) {
        let v: Value = serde_json::from_slice(json).unwrap_or_default();
        let cost = amount(&v["usage"]["cost"]).or(amount(&v["response"]["usage"]["cost"]));
        // Each says all of it until then.
        self.usd = cost.or(self.usd);
    }

    fn done(&mut self) -> Option<f64> {
        let all = std::mem::take(&mut self.text);
        match self.lines {
            // The last line can lack its end.
            true => self.line(&all),
            false => self.read(&all),
        }
        self.usd
    }
}
