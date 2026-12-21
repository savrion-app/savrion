//! Our own tools, such as the page in the browser tab, for an agent that speaks the Agent Client Protocol. Such an agent only takes tools from a
//! tool server, so this is one: an address on this computer that lives as long as the agent, and that only answers with a
//! secret that only this agent gets, over its own pipe. It isn't there for an agent that can't use it.

use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, oneshot};

/// What an agent may send us at once. It only names a few words.
const MOST: usize = 4 << 20;
/// Many agents give up on a tool after a minute. A picture can take longer, and then it still comes: in the chat.
const SOON: Duration = Duration::from_secs(45);
const LATER: &str = "This takes longer. It still goes on, and shows up in the chat by itself when it's ready. Don't ask for it \
    again: that would cost the user twice. Go on, or end your turn.";

impl Talk {
    /// For `mcpServers` of the chat.
    pub(super) fn page_server(&self) -> Option<Value> {
        // Every agent of this protocol can start a program that is a tool server. That one passes on to the address.
        let bridge = match self.can["mcpCapabilities"]["http"] == true {
            true => None,
            false => Some(self.page.bridge()?),
        };
        if !self.page.is_on() {
            return None;
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
        listener.set_nonblocking(true).ok()?;
        let port = listener.local_addr().ok()?.port();
        let listener = TcpListener::from_std(listener).ok()?;
        let secret = format!("Bearer {:016x}{:016x}{:016x}", random(), random(), random());
        let header = json!({ "name": "Authorization", "value": secret });
        let (heard, tools) = (self.heard.clone(), Arc::new(self.page.list()));
        tokio::spawn(async move {
            loop {
                let came = tokio::select! {
                    // The agent is gone.
                    () = heard.closed() => return,
                    came = listener.accept() => came,
                };
                if let Ok((stream, _)) = came {
                    tokio::spawn(serve(
                        stream,
                        port,
                        secret.clone(),
                        heard.clone(),
                        tools.clone(),
                    ));
                }
            }
        });
        let word = header["value"].as_str().unwrap_or_default();
        if let Some(program) = bridge {
            // Not in its arguments: other programs can read those.
            let env = [
                (super::bridge::PORT, port.to_string()),
                (super::bridge::WORD, word.into()),
            ];
            let env = env.map(|(name, value)| json!({ "name": name, "value": value }));
            return Some(
                json!({ "name": page::SERVER, "command": program, "args": [super::bridge::ARGUMENT], "env": env }),
            );
        }
        Some(
            json!({ "type": "http", "name": page::SERVER, "url": format!("http://127.0.0.1:{port}/"), "headers": [header] }),
        )
    }

    /// The agent uses it. That asks like every other step, whatever the agent itself asked before.
    pub(super) fn page_call(
        &mut self,
        name: String,
        input: Value,
        answer: oneshot::Sender<Value>,
        began: Arc<Notify>,
    ) {
        if self.stop.is_some() || !self.busy {
            return drop(answer.send(Words::no(STOPPED).mcp()));
        }
        self.flush();
        self.pages += 1;
        let tool = format!("\0page{}", self.pages);
        let (step, place) = self.page.step(new_id(), &name, &input);
        self.tools.insert(tool.clone(), Tool::new(&Value::Null));
        self.ask(Ask {
            key: format!("{name} {input}"),
            what: Asked::Page {
                name,
                input,
                answer,
                began,
            },
            tool: Some(tool),
            steps: vec![Read {
                step,
                place,
                after: None,
            }],
        });
    }

    pub(super) fn use_page(
        &mut self,
        tool: String,
        step: &Step,
        name: &str,
        input: &Value,
        answer: oneshot::Sender<Value>,
    ) {
        match self.page.read(name, input) {
            Ok(what) => {
                let ask = self.page.ask(Waits::Acp(tool, answer), step, what);
                self.emit(ask);
            }
            Err(why) => {
                self.close(&tool, false);
                let _ = answer.send(Words::no(why).mcp());
            }
        }
    }

    pub(super) fn page_said(&mut self, id: &str, said: &PageSaid) {
        let said = self.page.said(id, said);
        self.tool_said(said);
    }

    pub(super) fn made(&mut self, id: &str, said: &crate::MadeSaid) {
        let said = self.page.made(id, said);
        self.tool_said(said);
    }

    fn tool_said(&mut self, said: Option<(Waits, Words)>) {
        let Some((Waits::Acp(tool, answer), words)) = said else {
            return;
        };
        if let Some(t) = self.tools.get_mut(&tool) {
            t.output = words.text.clone();
        }
        self.close(&tool, words.ok);
        let _ = answer.send(words.mcp());
    }
}

/// Whether the agent tells or asks about our own tool. We ask about that ourselves, so it isn't shown twice. The names are how
/// agents write it, and the rest has to be exactly what our tool takes: a command can call itself anything.
pub(super) fn is_ours(call: &Value) -> bool {
    let name: String = text(&call["title"])
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let named = |tool: &str| {
        let tool = tool.replace('_', "");
        let rest = name.strip_prefix("mcp").unwrap_or(&name);
        let rest = rest.strip_prefix(page::SERVER).unwrap_or(rest);
        rest.strip_prefix(&tool)
            .is_some_and(|end| matches!(end, "" | "savrion" | "savrionmcpserver"))
    };
    let input = &call["rawInput"];
    let plain = matches!(text(&call["kind"]), "" | "other" | "fetch");
    if let Some(tool) = [crate::makes::PICTURE, crate::makes::SPEECH]
        .into_iter()
        .find(|t| named(t))
    {
        return plain && crate::makes::fits(tool, input);
    }
    let only = |o: &serde_json::Map<String, Value>| {
        o.keys().all(|k| ["do", "at", "text"].contains(&k.as_str()))
    };
    named(page::NAME) && input.as_object().is_some_and(only) && page::read(input).is_ok() && plain
}

async fn serve(
    mut stream: TcpStream,
    port: u16,
    secret: String,
    heard: UnboundedSender<Heard>,
    tools: Arc<Value>,
) {
    let Some((head, body)) = read(&mut stream).await else {
        return;
    };
    let post = head.lines().next().is_some_and(|l| l.starts_with("POST "));
    let header = |name: &str| {
        let its = head.lines().filter_map(|l| l.split_once(':'));
        its.filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_owned())
            .next()
    };
    // A page in a browser could reach this address too. It doesn't know the secret, and it always says where it's from.
    // Another name for this computer is how a page gets around that.
    let host = header("host")
        .is_none_or(|h| [format!("127.0.0.1:{port}"), format!("localhost:{port}")].contains(&h));
    let known =
        host && header("authorization").as_deref() == Some(&secret) && header("origin").is_none();
    let (code, said) = match (known, post, serde_json::from_slice::<Value>(&body)) {
        (false, ..) => ("401 Unauthorized", None),
        (_, false, _) => ("405 Method Not Allowed", None),
        (_, _, Err(_)) => ("400 Bad Request", None),
        (_, _, Ok(m)) if m["method"] == "tools/call" => {
            let (answer, hears) = oneshot::channel();
            let input = m["params"]["arguments"].clone();
            let name = page::plain(text(&m["params"]["name"])).to_string();
            let known = tools
                .as_array()
                .is_some_and(|l| l.iter().any(|t| t["name"] == name.as_str()));
            let paid = name != page::NAME;
            let began = Arc::new(Notify::new());
            let sent = known
                && heard
                    .send(Heard::Page(name, input, answer, began.clone()))
                    .is_ok();
            let mut hears = hears;
            // From the moment that it begins. The user may take all the time before a yes.
            let soon = async {
                began.notified().await;
                tokio::time::sleep(SOON).await;
            };
            let said = match sent {
                false => None,
                true if !paid => hears.await.ok(),
                true => {
                    match tokio::select! { said = &mut hears => Ok(said), () = soon => Err(()) } {
                        Ok(said) => said.ok(),
                        // Somebody still listens, or the answer would count as given up.
                        Err(_) => {
                            tokio::spawn(hears);
                            Some(
                                Words {
                                    ok: true,
                                    text: LATER.into(),
                                    picture: None,
                                }
                                .mcp(),
                            )
                        }
                    }
                }
            };
            let said = said.unwrap_or_else(|| Words::no(STOPPED).mcp());
            (
                "200 OK",
                Some(json!({ "jsonrpc": "2.0", "id": m["id"], "result": said })),
            )
        }
        (_, _, Ok(m)) => match page::serve(&m, &tools) {
            Some(said) => ("200 OK", Some(said)),
            None => ("202 Accepted", None),
        },
    };
    let body = said.map(|s| s.to_string()).unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all((head + &body).as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn read(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let (mut all, mut part) = (vec![], [0; 8192]);
    loop {
        let end = all.windows(4).position(|w| w == b"\r\n\r\n");
        if let Some(end) = end {
            let head = String::from_utf8_lossy(&all[..end]).into_owned();
            let length = head.lines().filter_map(|l| l.split_once(':'));
            let mut length = length
                .filter(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                .map(|(_, v)| v.trim().parse::<usize>());
            let length = length.next_back().unwrap_or(Ok(0)).ok()?;
            if length > MOST {
                return None;
            }
            while all.len() < end + 4 + length {
                match stream.read(&mut part).await {
                    Ok(n @ 1..) => all.extend_from_slice(&part[..n]),
                    _ => return None,
                }
            }
            return Some((head, all[end + 4..end + 4 + length].to_vec()));
        }
        match stream.read(&mut part).await {
            Ok(n @ 1..) if all.len() < MOST => all.extend_from_slice(&part[..n]),
            _ => return None,
        }
    }
}
