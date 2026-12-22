//! Services that the user connects with a key of their own, such as OpenAI, OpenRouter and ElevenLabs.
//!
//! The key lives in the store of the system (`keys`) and goes to the service only (`web`). Nothing here gives it to an agent:
//! what an agent wants is done for it, or passes `gate`, which puts the key in on the way out.

mod bytes;
mod gate;
pub mod keys;
mod pictures;
mod voice;
mod web;

pub use bytes::{Kind, look, measure};
pub use gate::{Gate, Pass, Rules};
pub use pictures::{Draw, Drawn, PictureModel, Shape, draw, picture_models};
pub use voice::{LONGEST, Spoken, Voice, speak, voices};

use serde_json::Value;
use std::time::Duration;

/// A key, or anything else that nobody may read back. It can't be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// None: this can't be a key. It ends up in a header, so only plain signs.
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        let plain = |b: u8| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\');
        ((8..=500).contains(&text.len()) && text.bytes().all(plain)).then(|| Self(text.into()))
    }

    pub(crate) fn show(&self) -> &str {
        &self.0
    }

    /// Takes the key out of a text, also when only its beginning or end is in there.
    pub fn hide(&self, text: &str) -> String {
        let mut text = text.replace(&self.0, "[key]");
        for part in [&self.0[..self.0.len().min(8)], &self.0[self.0.len() - 4..]] {
            text = text.replace(part, "[key]");
        }
        text
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Service {
    OpenAi,
    OpenRouter,
    ElevenLabs,
}

pub const ALL: [Service; 3] = [Service::OpenAi, Service::OpenRouter, Service::ElevenLabs];

impl Service {
    pub fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::ElevenLabs => "elevenlabs",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
            Self::ElevenLabs => "ElevenLabs",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        ALL.into_iter().find(|s| s.id() == id)
    }

    /// The only place a key of this service ever goes.
    fn address(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com",
            Self::OpenRouter => "https://openrouter.ai",
            Self::ElevenLabs => "https://api.elevenlabs.io",
        }
    }
}

/// Where the services are. An agent or a page has no say in it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Site {
    test: Option<u16>,
}

impl Site {
    /// Tests: a pretend service on this computer, with the paths of the real ones after `/<id>`.
    pub fn pretend(port: u16) -> Self {
        Self { test: Some(port) }
    }

    fn url(self, service: Service, path: &str) -> String {
        match self.test {
            Some(port) => format!("http://127.0.0.1:{port}/{}{path}", service.id()),
            None => format!("{}{path}", service.address()),
        }
    }
}

/// One service with its key.
#[derive(Debug, Clone)]
pub struct Line {
    pub service: Service,
    pub key: Secret,
    pub site: Site,
}

/// What a request cost. Both None: the service didn't say.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cost {
    /// US dollars.
    pub usd: Option<f64>,
    /// Credits of the user's plan at the service.
    pub credits: Option<f64>,
    /// Counted by us from what the service says it used, with its published prices.
    pub about: bool,
}

/// Why it didn't work, in words for the user.
#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    Away,
    Slow,
    /// No safe connection could be made.
    Unsafe,
    WrongKey,
    /// The key is right, and may not do this.
    MayNot(String),
    NoCredit,
    /// The limit that the user set for this key at the service itself.
    KeyLimit,
    Busy,
    Down,
    /// The service said no, with its own reason. Somebody else's words.
    Refused(String),
    /// What came back isn't what was asked for.
    Odd(&'static str),
    /// Something on this computer.
    Here(String),
}

impl Trouble {
    pub fn say(&self, service: Service) -> String {
        let name = service.name();
        match self {
            Self::Away => {
                format!("{name} can’t be reached. Check your internet connection and try again.")
            }
            Self::Slow => format!(
                "{name} took too long to answer. If it did finish, it can still show up in your costs there."
            ),
            Self::Unsafe => format!(
                "No safe connection to {name} could be made. Something between this computer and {name} may be reading along."
            ),
            Self::WrongKey => format!(
                "{name} doesn’t accept this key. Make a new one there and replace it in Settings, Connections."
            ),
            Self::MayNot(why) if why.is_empty() => {
                format!("This {name} key isn’t allowed to do that.")
            }
            Self::MayNot(why) => {
                format!("This {name} key isn’t allowed to do that. {name} says: {why}")
            }
            Self::NoCredit => {
                format!("There is no credit left at {name}. Add some there and try again.")
            }
            Self::KeyLimit => format!("The spending limit of this key at {name} is reached."),
            Self::Busy => {
                format!("{name} is getting too many requests now. Try again in a minute.")
            }
            Self::Down => format!("{name} has a problem now. Try again later."),
            Self::Refused(why) if why.is_empty() => format!("{name} refused this."),
            Self::Refused(why) => format!("{name} refused this. It says: {why}"),
            Self::Odd(what) => {
                format!("{name} sent back something that isn’t {what}, so Savrion threw it away.")
            }
            Self::Here(why) => why.clone(),
        }
    }
}

impl From<web::Fail> for Trouble {
    fn from(f: web::Fail) -> Self {
        match f {
            web::Fail::Away => Self::Away,
            web::Fail::Slow => Self::Slow,
            web::Fail::Unsafe => Self::Unsafe,
            web::Fail::Broken => Self::Odd("a whole answer"),
            web::Fail::TooLarge => Self::Odd("a normal size"),
            web::Fail::Here(why) => Self::Here(why),
        }
    }
}

/// Words of a service for on the screen: one short line, without signs that steer a text and without the key.
fn plain(text: &str, key: &Secret) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    let flat: String = text
        .chars()
        .take(4_000)
        .map(|c| if odd(c) { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = key.hide(&flat).chars().take(240).collect();
    short.trim().into()
}

/// What an answer that isn't a yes means.
fn refusal(line: &Line, status: u16, body: &[u8]) -> Trouble {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let (e, d) = (&v["error"], &v["detail"]);
    let first = |all: &[&Value]| {
        let one = all.iter().find_map(|v| v.as_str());
        one.unwrap_or_default().to_string()
    };
    let said = first(&[&e["message"], &d["message"], &d[0]["msg"], d, e]);
    let said = plain(&said, &line.key);
    // OpenAI and ElevenLabs have words for it, OpenRouter says who stopped it.
    let mut why = [
        &e["code"],
        &e["type"],
        &d["status"],
        &d["code"],
        &e["metadata"]["limit_source"],
    ]
    .iter()
    .filter_map(|v| v.as_str())
    .collect::<Vec<_>>()
    .join(" ");
    why.push(' ');
    let has = |all: &[&str]| all.iter().any(|w| why.contains(w));
    if has(&[
        "insufficient_quota",
        "credit_balance",
        "quota_exceeded",
        "openrouter_credits",
        "billing",
        "spend_limit",
    ]) {
        return Trouble::NoCredit;
    }
    if has(&["openrouter_key_limit"]) {
        return Trouble::KeyLimit;
    }
    if has(&["in_flight"]) {
        return Trouble::Busy;
    }
    match status {
        _ if has(&["missing_permissions"]) => Trouble::MayNot(said),
        401 => Trouble::WrongKey,
        402 => Trouble::NoCredit,
        403 => Trouble::MayNot(said),
        408 | 504 | 524 => Trouble::Slow,
        429 | 529 => Trouble::Busy,
        500.. => Trouble::Down,
        _ => Trouble::Refused(said),
    }
}

/// The version of a package that npm calls the latest. Anybody may ask that, and nothing of the user goes along.
pub async fn latest(package: &str) -> Option<String> {
    let ask = web::Ask {
        url: format!(
            "https://registry.npmjs.org/-/package/{}/dist-tags",
            package.replace('/', "%2f")
        ),
        key: None,
        accept: "application/json",
        body: None,
        patience: Some(QUICK),
    };
    let answer = web::open(ask).await.ok()?;
    if answer.status != 200 {
        return None;
    }
    let told: Value = serde_json::from_slice(&answer.all(WORDS).await.ok()?).ok()?;
    Some(told["latest"].as_str()?.to_owned())
}

/// The largest answer without a file in it.
const WORDS: usize = 32 << 20;
const QUICK: Duration = Duration::from_secs(30);

impl Line {
    fn ask(&self, path: &str) -> web::Ask<'_> {
        let (name, before) = match self.service {
            Service::ElevenLabs => ("xi-api-key", ""),
            _ => ("Authorization", "Bearer "),
        };
        web::Ask {
            url: self.site.url(self.service, path),
            key: Some((name, before, &self.key)),
            accept: "application/json",
            body: None,
            patience: Some(QUICK),
        }
    }

    /// Asks for something that is told in JSON.
    async fn json(&self, ask: web::Ask<'_>, most: usize) -> Result<Value, Trouble> {
        let answer = web::open(ask).await?;
        let status = answer.status;
        let body = answer.all(most).await?;
        if status != 200 {
            return Err(refusal(self, status, &body));
        }
        serde_json::from_slice(&body).map_err(|_| Trouble::Odd("an answer it can read"))
    }

    /// The same for a picture that can come in steps. Each one that isn't the last goes to `drafts`, looked at. A service
    /// that sends all at once does that here too.
    async fn steps(
        &self,
        ask: web::Ask<'_>,
        most: usize,
        drafts: &(dyn Fn(Vec<u8>) + Sync),
    ) -> Result<Value, Trouble> {
        let mut answer = web::open(ask).await?;
        let kind = answer.header("content-type").unwrap_or_default();
        if answer.status != 200 || !kind.contains("event-stream") {
            let status = answer.status;
            let body = answer.all(most).await?;
            if status != 200 {
                return Err(refusal(self, status, &body));
            }
            return serde_json::from_slice(&body)
                .map_err(|_| Trouble::Odd("an answer it can read"));
        }
        let (mut rest, mut seen, mut all) = (vec![], 0, 0);
        while let Some(part) = answer.next().await? {
            all += part.len();
            rest.extend_from_slice(&part);
            // A few drafts and the picture.
            if rest.len() > most || all > most * 5 {
                return Err(web::Fail::TooLarge.into());
            }
            while let Some(at) = rest[seen..].iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = rest.drain(..=seen + at).collect();
                seen = 0;
                let Some(json) = line.strip_prefix(b"data:") else {
                    continue;
                };
                let Ok(v) = serde_json::from_slice::<Value>(json) else {
                    continue;
                };
                let what = v["type"].as_str().unwrap_or_default();
                if what == "error" {
                    return Err(refusal(self, 400, json));
                } else if what.ends_with(".partial_image") {
                    if let Some(bytes) = pictures::inside(&v["b64_json"]) {
                        drafts(bytes);
                    }
                } else if what.ends_with(".completed") {
                    return Ok(serde_json::json!({ "data": [v], "usage": v["usage"] }));
                }
            }
            seen = rest.len();
        }
        Err(Trouble::Odd("a whole answer"))
    }

    /// Whether the key works, without spending anything. The text is what the service says about it: what is left.
    pub async fn check(&self) -> Result<Option<String>, Trouble> {
        match self.service {
            Service::OpenAi => match self.json(self.ask("/v1/models"), WORDS).await {
                // A key that may only make pictures can't see that list, and is fine.
                Ok(_) | Err(Trouble::MayNot(_)) => Ok(None),
                Err(t) => Err(t),
            },
            Service::OpenRouter => {
                let v = self.json(self.ask("/api/v1/key"), WORDS).await?;
                let left = v["data"]["limit_remaining"].as_f64();
                Ok(left.map(|l| format!("${:.2} left on this key", l.max(0.0))))
            }
            Service::ElevenLabs => {
                voices(self).await?;
                // A key can lack the right for this one. That's fine.
                let ask = self.ask("/v1/user/subscription");
                let Ok(v) = self.json(ask, WORDS).await else {
                    return Ok(None);
                };
                let n = |k: &str| v[k].as_u64();
                Ok(n("character_limit")
                    .zip(n("character_count"))
                    .map(|(all, used)| {
                        format!("{} credits left", thousands(all.saturating_sub(used)))
                    }))
            }
        }
    }

    /// The models of OpenRouter that an agent can use: they write text and can use tools.
    pub async fn agent_models(&self) -> Result<Vec<AgentModel>, Trouble> {
        let v = self.json(self.ask("/api/v1/models"), WORDS).await?;
        let has = |v: &Value, w: &str| {
            v.as_array()
                .is_some_and(|l| l.iter().any(|x| x.as_str() == Some(w)))
        };
        let all = v["data"]
            .as_array()
            .ok_or(Trouble::Odd("a list of models"))?;
        let one = |m: &Value| {
            let id = m["id"].as_str().filter(|i| is_model(i))?;
            // One that answers hours later, or that makes pictures, is no help to an agent.
            let fits = has(&m["supported_parameters"], "tools")
                && has(&m["architecture"]["output_modalities"], "text")
                && !has(&m["architecture"]["output_modalities"], "image")
                && !id.ends_with(":batch");
            let name = plain(m["name"].as_str().unwrap_or(id), &self.key);
            let efforts = m["reasoning"]["supported_efforts"].as_array();
            let efforts = efforts
                .into_iter()
                .flatten()
                .filter_map(|e| Some(e.as_str()?.into()));
            fits.then(|| AgentModel {
                id: id.into(),
                name,
                efforts: efforts.collect(),
            })
        };
        Ok(all.iter().filter_map(one).collect())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentModel {
    pub id: String,
    pub name: String,
    /// In the words of OpenRouter: low, medium, high, xhigh, max.
    pub efforts: Vec<String>,
}

/// The name of a model goes into settings of agents and in addresses, so only what such a name has.
pub fn is_model(id: &str) -> bool {
    (1..=120).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:~".contains(&b))
        && !id.contains("..")
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod pretend;
#[cfg(test)]
mod tests;
