//! Whether this computer has internet, for a message that would otherwise start an agent that can't reach its company.
//!
//! **Only a sure "no" holds a message.** Windows can say that there is no internet when there is: behind a proxy, with some
//! VPNs, or when its own test address is blocked. So its "yes" counts, and its "no" only counts when there is also no way out
//! at all, or when the company of the agent itself can't be reached. A network that has a way out but goes nowhere looks like
//! internet until Windows notices.
//!
//! Nothing goes over the network unless Windows says that there is none: then the address that the agent itself would use is
//! tried, and nothing is sent to it.

use crate::engine::Engine;
use protocol::*;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::time::Duration;

/// How often a message that waits looks again. Without a way out that costs a few microseconds.
pub const EVERY: Duration = Duration::from_secs(3);
/// The address of the company is tried only every so many looks.
pub const DEEP: u32 = 5;
const REACH: Duration = Duration::from_secs(4);
/// With `--fake`, while this file is in the data folder there is no internet.
const PRETEND: &str = "pretend-offline";

/// What an agent needs the internet for.
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    host: &'static str,
    agent: AgentKind,
    /// Where the agent keeps its settings. It can use a server on this computer.
    home: Option<PathBuf>,
}

/// None: its model can be on this computer, or it works on another one, so nothing waits. Also when we can't tell.
pub fn needs(e: &Engine, task: &Task) -> Option<Need> {
    if task.spot.is_some() {
        return None;
    }
    let preset = match task.agent {
        AgentKind::Acp(_) => {
            let all = e.hub.agents();
            let own = all.into_iter().find(|a| a.kind == task.agent);
            own.and_then(|a| a.acp?.preset)
        }
        _ => None,
    };
    let host = host(task.agent, preset.as_deref(), task.model.as_deref())?;
    let home = match e.accounts.find(task.agent, &task.account) {
        Ok(Some(one)) => Some(one.folder),
        _ => e.plugins.home(task.agent),
    };
    let home = home.filter(|_| matches!(task.agent, AgentKind::Claude | AgentKind::Codex));
    Some(Need {
        host,
        agent: task.agent,
        home,
    })
}

fn host(agent: AgentKind, preset: Option<&str>, model: Option<&str>) -> Option<&'static str> {
    if model.is_some_and(crate::connect::through) {
        return Some("openrouter.ai");
    }
    // Agents that work with many companies write the name of the company before the model.
    let company = model.and_then(|m| m.split_once('/')).map(|(c, _)| c);
    match agent {
        AgentKind::Claude => Some("api.anthropic.com"),
        AgentKind::Codex => Some("chatgpt.com"),
        AgentKind::Fake => company.is_none().then_some("example.com"),
        AgentKind::OpenCode | AgentKind::Acp(_) => match company {
            Some("anthropic") => Some("api.anthropic.com"),
            Some("openai") => Some("api.openai.com"),
            Some("google" | "gemini") => Some("generativelanguage.googleapis.com"),
            Some("openrouter") => Some("openrouter.ai"),
            Some("opencode") => Some("opencode.ai"),
            Some("github-copilot") => Some("api.githubcopilot.com"),
            Some("xai") => Some("api.x.ai"),
            Some("groq") => Some("api.groq.com"),
            Some("mistral") => Some("api.mistral.ai"),
            Some("deepseek") => Some("api.deepseek.com"),
            Some(_) => None,
            // These only work with their own company.
            None => match preset? {
                "gemini" | "antigravity" => Some("generativelanguage.googleapis.com"),
                "cursor" => Some("api2.cursor.sh"),
                "kiro" => Some("kiro.dev"),
                "devin" => Some("api.devin.ai"),
                "amp" => Some("ampcode.com"),
                _ => None,
            },
        },
    }
}

/// The answer that takes no time. None: ask.
pub fn known(e: &Engine) -> Option<bool> {
    e.fake.then(|| !e.data.join(PRETEND).exists())
}

/// There is no internet for this, and that is sure at once. Quick when there is a way out.
pub fn surely_none(e: &Engine, need: &Need) -> bool {
    match known(e) {
        Some(online) => !online,
        None => !way_out() && proxy(var).is_none() && says() != Some(true) && !need.elsewhere(),
    }
}

/// Whether the agent can reach its company, as far as anyone can tell. `deep`: also tries that when only Windows says no.
pub async fn there(need: Need, deep: bool) -> bool {
    let host = need.host;
    let look = move || (says(), way_out(), need.elsewhere());
    let Ok((says, way, elsewhere)) = tokio::task::spawn_blocking(look).await else {
        return true;
    };
    match sure(says, way, elsewhere, proxy(var).is_some()) {
        Some(sure) => sure,
        None => deep && reach(proxy(var).unwrap_or_else(|| (host.into(), 443))).await,
    }
}

/// None: only trying it can tell.
fn sure(says: Option<bool>, way_out: bool, elsewhere: bool, proxy: bool) -> Option<bool> {
    match says {
        _ if elsewhere => Some(true),
        Some(true) => Some(true),
        _ if proxy => None,
        _ if !way_out => Some(false),
        Some(false) => None,
        // Only Windows tells more than whether there is a way out.
        None => Some(true),
    }
}

/// A way to an address on the internet. Nothing is sent: the system only looks in its own list.
fn way_out() -> bool {
    let four = (
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
        SocketAddr::from((Ipv4Addr::new(192, 88, 99, 1), 443)),
    );
    let far = Ipv6Addr::new(0x2001, 0x4860, 0x4860, 0, 0, 0, 0, 0x8888);
    let six = (
        SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        SocketAddr::from((far, 443)),
    );
    [four, six]
        .iter()
        .any(|(from, to)| UdpSocket::bind(from).is_ok_and(|s| s.connect(to).is_ok()))
}

async fn reach(at: (String, u16)) -> bool {
    let connect = tokio::net::TcpStream::connect(at);
    matches!(tokio::time::timeout(REACH, connect).await, Ok(Ok(_)))
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// The proxy that the agents get from the environment.
fn proxy(var: impl Fn(&str) -> Option<String>) -> Option<(String, u16)> {
    let all = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"];
    let said = all.into_iter().find_map(var)?;
    let rest = said.trim().split_once("://").map_or(said.trim(), |s| s.1);
    let place = rest.split(['/', '?']).next()?.rsplit('@').next()?;
    let (host, port) = match place.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => (host, port.parse().ok()?),
        _ => (place, 80),
    };
    let host = host.trim_matches(['[', ']']);
    (!host.is_empty()).then(|| (host.into(), port))
}

impl Need {
    /// The user gave the agent another address than that of its company. It can be a model on this computer.
    fn elsewhere(&self) -> bool {
        self.elsewhere_by(var)
    }

    fn elsewhere_by(&self, var: impl Fn(&str) -> Option<String>) -> bool {
        let read = |name: &str| std::fs::read_to_string(self.home.as_deref()?.join(name)).ok();
        match self.agent {
            // One that came from Claude Code itself is left out when an agent starts.
            AgentKind::Claude => {
                let own = var("ANTHROPIC_BASE_URL").is_some() && var("CLAUDECODE").is_none();
                own || read("settings.json").is_some_and(|text| {
                    serde_json::from_str::<serde_json::Value>(&text)
                        .is_ok_and(|s| s["env"]["ANTHROPIC_BASE_URL"].is_string())
                })
            }
            AgentKind::Codex => {
                let other = |t: toml::Table| {
                    let name = t.get("model_provider").and_then(|v| v.as_str());
                    name.is_some_and(|n| n != "openai") || t.contains_key("openai_base_url")
                };
                var("OPENAI_BASE_URL").is_some()
                    || read("config.toml").is_some_and(|t| t.parse().is_ok_and(other))
            }
            _ => false,
        }
    }
}

/// What Windows itself says, the same as the picture beside the clock. None: it doesn't say.
#[cfg(windows)]
fn says() -> Option<bool> {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    // SAFETY: COM begins and ends on this thread, and the object is gone before it ends.
    unsafe {
        // Another kind of COM can be open on this thread already. That works too, and isn't ours to end.
        let ours = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let ask = || -> windows::core::Result<bool> {
            let all: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
            Ok(all.IsConnectedToInternet()?.as_bool())
        };
        let said = ask().ok();
        if ours {
            CoUninitialize();
        }
        said
    }
}

#[cfg(not(windows))]
fn says() -> Option<bool> {
    None
}

/// Only used by a test that puts settings somewhere.
#[cfg(test)]
fn need(agent: AgentKind, home: &std::path::Path) -> Need {
    Need {
        host: "",
        agent,
        home: Some(home.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_saying_no_is_not_enough() {
        // Windows, a way out, a server of your own, a proxy.
        assert_eq!(sure(Some(true), false, false, false), Some(true));
        assert_eq!(sure(Some(false), false, false, false), Some(false));
        assert_eq!(sure(Some(false), true, false, false), None, "try it");
        assert_eq!(sure(Some(false), false, false, true), None, "try the proxy");
        assert_eq!(sure(Some(false), false, true, false), Some(true));
        assert_eq!(sure(None, true, false, false), Some(true));
        assert_eq!(sure(None, false, false, false), Some(false));
    }

    #[test]
    fn a_model_on_this_computer_never_waits() {
        let acp = AgentKind::Acp(AcpId::new("mine").unwrap());
        for (agent, preset, model) in [
            (AgentKind::OpenCode, None, Some("ollama/qwen3")),
            (AgentKind::OpenCode, None, Some("lmstudio/gemma")),
            (AgentKind::OpenCode, None, None),
            (acp, None, None),
            (acp, Some("goose"), None),
            (acp, Some("gemini"), Some("ollama/gemma")),
        ] {
            assert_eq!(host(agent, preset, model), None, "{agent:?} {model:?}");
        }
        for (agent, preset, model) in [
            (AgentKind::Claude, None, None),
            (AgentKind::Codex, None, Some("gpt")),
            (AgentKind::OpenCode, None, Some("anthropic/claude")),
            (acp, Some("gemini"), None),
            (acp, Some("goose"), Some("openrouter/auto")),
        ] {
            assert!(host(agent, preset, model).is_some(), "{agent:?} {model:?}");
        }
    }

    #[test]
    fn an_own_address_in_the_settings_never_waits() {
        let none = |_: &str| None;
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        let (claude, codex) = (
            need(AgentKind::Claude, dir.path()),
            need(AgentKind::Codex, dir.path()),
        );
        assert!(!claude.elsewhere_by(none) && !codex.elsewhere_by(none));
        write("settings.json", r#"{"model":"opus","env":{"A":"1"}}"#);
        write(
            "config.toml",
            "model = \"gpt\"\nmodel_provider = \"openai\"\n",
        );
        assert!(!claude.elsewhere_by(none) && !codex.elsewhere_by(none));
        write(
            "settings.json",
            r#"{"env":{"ANTHROPIC_BASE_URL":"http://localhost:4000"}}"#,
        );
        write("config.toml", "model_provider = \"ollama\"\n");
        assert!(claude.elsewhere_by(none) && codex.elsewhere_by(none));
        std::fs::remove_file(dir.path().join("settings.json")).unwrap();
        let own = |n: &str| (n == "ANTHROPIC_BASE_URL").then(|| "http://localhost".to_string());
        assert!(claude.elsewhere_by(own));
        // Set by Claude Code itself, and not for the agents that we start.
        assert!(!claude.elsewhere_by(|n| (n != "OPENAI_BASE_URL").then(|| "1".into())));
    }

    #[test]
    fn a_proxy_is_read_from_the_environment() {
        let of = |v: &str| proxy(|n| (n == "HTTPS_PROXY").then(|| v.to_string()));
        assert_eq!(
            of("http://user:pw@proxy.test:3128/"),
            Some(("proxy.test".into(), 3128))
        );
        assert_eq!(of("proxy.test"), Some(("proxy.test".into(), 80)));
        assert_eq!(of("http://[::1]:8080"), Some(("::1".into(), 8080)));
        assert_eq!(proxy(|_| None), None);
    }

    #[tokio::test]
    async fn only_a_real_connection_counts_as_reached() {
        let here = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = here.local_addr().unwrap().port();
        assert!(reach(("127.0.0.1".into(), port)).await);
        drop(here);
        assert!(!reach(("127.0.0.1".into(), port)).await);
    }

    /// Prints what this computer says. It can be offline, so there is nothing to check but that it answers.
    #[test]
    fn this_computer_answers() {
        let began = std::time::Instant::now();
        println!("says {:?}, a way out {}", says(), way_out());
        println!("in {:?}", began.elapsed());
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
