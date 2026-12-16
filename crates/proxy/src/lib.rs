//! The only way to the internet for an agent in the sandbox.
//!
//! One [`Proxy`] for each task, on 127.0.0.1, with a secret of its own. It speaks HTTP/1 and CONNECT, lets a list of
//! names through and tells the engine about every connection.
//!
//! # What it can't see
//!
//! **It doesn't open encrypted traffic.** For HTTPS it knows the name, the time and how many bytes went each way, and
//! nothing else. So:
//!
//! - Whoever may send to a name can send anything to it. Allowing `github.com` also allows uploading to any account.
//! - Inside TLS an agent can ask a large host for another of its sites ("domain fronting"). The name at the start of
//!   the connection is checked, but not what comes after it, nor an encrypted second name (ECH).
//! - SSH passes on port 22 only, to a server that speaks SSH first. After that only the bytes are counted.
//! - With a company proxy, that proxy looks up the name once more and makes the real connection. We refuse a name that
//!   we see leads to a local address. A name that only the company proxy can look up, or that changes between the two
//!   lookups, is up to that proxy.
//! - With a login for the company proxy, an error page over plain `http://` is replaced by its status, because the page
//!   can show that login.
//!
//! Plain `ws://` doesn't work. `wss://` does.
//!
//! And it only helps when the sandbox closes every other way out.

mod company;
mod flow;
mod http;
mod names;
#[cfg(test)]
mod tests;
mod tls;

pub use company::Company;
pub use names::Rule;

use flow::Shared;
use names::{Host, Target};
use protocol::{Problem, ProblemKind};
use std::collections::{HashSet, VecDeque};
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::sleep;

/// Connections that didn't show the secret yet. A new one pushes out the oldest, so nobody can keep the door shut.
const DOOR: usize = 128;

/// What happens with a name that isn't in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// The connection waits for [`Proxy::allow`] or [`Proxy::refuse`].
    Ask,
    Refuse,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub at: SystemTime,
    /// Of the connection.
    pub id: u64,
    /// Small letters, and an IPv6 address in brackets. Empty when the secret was wrong.
    pub host: String,
    /// The end of `host` that counts, the part someone registered: `evil.nl` of `github.com.evil.nl`. Show it clearly,
    /// anyone can put a known name before it. Comes from a short list of shared endings that isn't complete.
    pub site: String,
    pub port: u16,
    pub what: What,
}

/// After `Open` always comes one `Done` or one `Refused`.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// May the task go here? Asked once, however many connections wait for the answer. A yes is a rule that fits both
    /// the name and the port, such as `example.com:8443`.
    Ask,
    /// It's in the list. The name is looked up and connected to now.
    Open,
    /// `error`: it went wrong on the way. Never has anything secret in it.
    Done {
        sent: u64,
        received: u64,
        error: Option<String>,
    },
    Refused {
        why: Why,
        sent: u64,
        received: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Not in the list, taken off it, or nobody answered.
    NotAllowed,
    /// This computer or its network, maybe behind a name that looks fine.
    Local,
    /// The Host header or the TLS name is another one than the connection was asked for.
    OtherName,
    /// Written in a way that servers could read differently.
    Broken,
    /// Another program or task tried to use this proxy.
    Secret,
}

struct List {
    rules: Vec<Rule>,
    refused: HashSet<Target>,
    unknown: Unknown,
}

impl List {
    /// None: nobody knows.
    fn says(&self, target: &Target) -> Option<bool> {
        // A no was about exactly this name, so it wins from a wide rule.
        if self.refused.contains(target) {
            return Some(false);
        }
        let yes = self.rules.iter().any(|r| r.fits(target));
        (yes || self.unknown == Unknown::Refuse).then_some(yes)
    }
}

/// How long we wait, so a slow or silent client can't hold a place forever.
#[derive(Clone, Copy)]
struct Times {
    /// For all headers of the first request, with the secret.
    login: Duration,
    /// For what comes first in a tunnel.
    head: Duration,
    connect: Duration,
    /// For an answer of the user. The question stays after that, so a later try still works.
    answer: Duration,
    /// For the server, after the client is done.
    rest: Duration,
}

const TIMES: Times = Times {
    login: Duration::from_secs(5),
    head: Duration::from_secs(30),
    connect: Duration::from_secs(15),
    answer: Duration::from_secs(300),
    rest: Duration::from_secs(60),
};

/// Stops when it's dropped: every connection is cut, and after their last events the channel closes.
pub struct Proxy {
    list: watch::Sender<List>,
    shared: Arc<Shared>,
    port: u16,
    secret: String,
}

impl Proxy {
    /// Needs a tokio runtime.
    ///
    /// Read the events all the time. Nothing gets out without a place for its event, so if nobody reads them the task
    /// has no internet.
    pub async fn start(
        rules: Vec<Rule>,
        unknown: Unknown,
        company: Option<Company>,
    ) -> Result<(Proxy, mpsc::Receiver<Event>), Problem> {
        Proxy::start_with(rules, unknown, |login, events| {
            Shared::new(login, events, company, TIMES)
        })
        .await
    }

    async fn start_with(
        rules: Vec<Rule>,
        unknown: Unknown,
        shared: impl FnOnce(String, mpsc::Sender<Event>) -> Shared,
    ) -> Result<(Proxy, mpsc::Receiver<Event>), Problem> {
        let failed = |e: &dyn std::fmt::Display| {
            problem(
                "The internet for this task couldn't be set up.",
                Some(e.to_string()),
            )
        };
        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|e| failed(&e))?;
        let secret: String = random.iter().map(|b| format!("{b:02x}")).collect();

        // Only this exact address: Windows then refuses another program that tries to take over the port.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|e| failed(&e))?;
        let port = listener.local_addr().map_err(|e| failed(&e))?.port();

        let (events, out) = mpsc::channel(256);
        let login = company::base64(format!("savrion:{secret}").as_bytes());
        let shared = Arc::new(shared(login, events));
        let (list, seen) = watch::channel(List {
            rules,
            refused: HashSet::new(),
            unknown,
        });
        tokio::spawn(listen(listener, shared.clone(), seen));
        let proxy = Proxy {
            list,
            shared,
            port,
            secret,
        };
        Ok((proxy, out))
    }

    /// With the secret in it. Only for the programs of this task.
    pub fn url(&self) -> String {
        format!("http://savrion:{}@127.0.0.1:{}", self.secret, self.port)
    }

    /// For the environment of the agent. Its own dev servers inside the sandbox don't go through here.
    pub fn env(&self) -> Vec<(String, String)> {
        let mut env = vec![("NODE_USE_ENV_PROXY".into(), "1".into())];
        for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
            env.push((name.into(), self.url()));
            env.push((name.to_lowercase(), self.url()));
        }
        for name in ["NO_PROXY", "no_proxy"] {
            env.push((name.into(), "localhost,127.0.0.1,::1".into()));
        }
        env
    }

    /// Replaces the list. Cuts connections to names that aren't in it anymore, and forgets what was refused.
    pub fn set(&self, rules: Vec<Rule>, unknown: Unknown) {
        self.change(|list, asked| {
            asked.clear();
            *list = List {
                rules,
                refused: HashSet::new(),
                unknown,
            };
        });
    }

    /// Adds one rule. Connections that waited for it go on. A rule for exactly a name also takes back a no to it, a wide
    /// rule doesn't.
    pub fn allow(&self, rule: Rule) {
        self.change(|list, asked| {
            asked.retain(|t| !rule.fits(t));
            list.refused.retain(|t| rule.below || !rule.fits(t));
            list.rules.push(rule);
        });
    }

    /// The user said no to this [`What::Ask`], with the name and port from it. It isn't asked again.
    pub fn refuse(&self, host: &str, port: u16) {
        if let Ok(host) = Host::parse(host) {
            self.change(|list, asked| {
                let target = Target { host, port };
                asked.remove(&target);
                list.refused.insert(target);
            });
        }
    }

    fn change(&self, how: impl FnOnce(&mut List, &mut HashSet<Target>)) {
        self.list
            .send_modify(|list| how(list, &mut lock(&self.shared.asked)));
    }
}

async fn listen(listener: TcpListener, shared: Arc<Shared>, mut list: watch::Receiver<List>) {
    let mut door: VecDeque<oneshot::Sender<()>> = VecDeque::new();
    let mut id = 0;
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            changed = list.changed() => match changed {
                Ok(()) => continue,
                Err(_) => return,
            },
        };
        let Ok((client, _)) = accepted else {
            // For example no more sockets. Waiting is all we can do.
            sleep(Duration::from_millis(50)).await;
            continue;
        };
        id += 1;
        door.retain(|waits| !waits.is_closed());
        if door.len() >= DOOR {
            // Dropping it ends that connection.
            door.pop_front();
        }
        let (waits, out) = oneshot::channel();
        door.push_back(waits);
        let (shared, list) = (shared.clone(), list.clone());
        tokio::spawn(async move { shared.serve(client, id, list, out).await });
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn problem(text: &str, detail: Option<String>) -> Problem {
    Problem {
        kind: ProblemKind::Other,
        text: text.into(),
        detail,
    }
}
