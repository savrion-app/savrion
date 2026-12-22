//! Signing in to an online tool server with the installed programs. The service is a pretend one on this computer
//! (`pretend/service.mjs`), the settings of the agents are folders of this test, and this test is the browser: nothing
//! opens, no account is used and no message goes to a model. Only for the machines of GitHub.

use agents::{Plugs, Runs, Server, SignEnd, plug_sign_in, plug_sign_out};
use protocol::{AgentKind, PlugState};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use tokio::sync::Notify;

struct Service(Child, u16);
impl Service {
    fn start(how: &str) -> Service {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pretend/service.mjs");
        let mut c = Command::new("node");
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        let c = c.args([file, how]);
        let mut child = c
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        // The rest is only read, so that it never waits for us.
        std::thread::spawn(move || out.read_to_end(&mut vec![]));
        let said: serde_json::Value = serde_json::from_str(&line).unwrap();
        Service(child, said["port"].as_u64().unwrap() as u16)
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

/// Opens a page of this computer, and gives where it sends the browser.
fn visit(url: &str) -> Option<String> {
    let (host, path) = url.strip_prefix("http://")?.split_once('/')?;
    let mut s = TcpStream::connect(host).ok()?;
    write!(
        s,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut said = String::new();
    let _ = s.read_to_string(&mut said);
    let to = said.lines().find_map(|l| {
        let (name, value) = l.split_once(": ")?;
        name.eq_ignore_ascii_case("location")
            .then(|| value.to_string())
    });
    to
}

async fn whole(agent: AgentKind, var: &str) {
    for (how, end) in [("yes", SignEnd::In), ("no", SignEnd::Refused)] {
        let (service, home) = (Service::start(how), tempfile::tempdir().unwrap());
        // Codex would use the store of the system otherwise.
        std::fs::write(
            home.path().join("config.toml"),
            "mcp_oauth_credentials_store = \"file\"\n",
        )
        .unwrap();
        let env = [(var.to_string(), home.path().to_string_lossy().into_owned())];
        let name = "pretend";
        let plugs = || Plugs {
            added: vec![Server {
                name: name.into(),
                runs: Runs::Address {
                    url: format!("http://127.0.0.1:{}/mcp", service.1),
                },
                names: vec![],
                headers: vec![],
            }],
            ..Plugs::default()
        };
        let browser = |url: String| {
            assert!(url.contains("code_challenge_method=S256"), "PKCE");
            std::thread::spawn(move || visit(&url).and_then(|to| visit(&to)));
        };
        let said = plug_sign_in(agent, plugs(), name, &env, &Notify::new(), browser).await;
        assert_eq!(said, Ok(end));
        let names = [name.to_string()];
        let works = async || {
            let said = agents::try_servers(agent, plugs(), &names, &env).await;
            said.unwrap()[0].1 == PlugState::Works
        };
        assert_eq!(works().await, end == SignEnd::In);
        if end == SignEnd::In {
            plug_sign_out(agent, plugs(), name, &env).await.unwrap();
            assert!(!works().await, "it's out again");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn claude_signs_in_and_out() {
    whole(AgentKind::Claude, "CLAUDE_CONFIG_DIR").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn codex_signs_in_and_out() {
    whole(AgentKind::Codex, "CODEX_HOME").await;
}
