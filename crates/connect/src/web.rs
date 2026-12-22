//! Asks a service something, with the `curl` of the system. Windows, macOS and most of Linux have it, updates use it too, and
//! ending it ends the request.
//!
//! **The key goes in over its input.** Arguments and the environment of a program can be read by any other program of the
//! user. What is sent stands in a file for that moment, because the input is taken: it has no key in it.

use crate::Secret;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdout, Command};

#[derive(Debug, PartialEq)]
pub enum Fail {
    Away,
    Slow,
    Unsafe,
    Broken,
    TooLarge,
    Here(String),
}

pub struct Ask<'a> {
    pub url: String,
    /// The header, what comes before the key in it, and the key. None: it's something that anybody may ask.
    pub key: Option<(&'static str, &'static str, &'a Secret)>,
    pub accept: &'a str,
    /// JSON. None: only asks.
    pub body: Option<Vec<u8>>,
    /// None: as long as it takes.
    pub patience: Option<Duration>,
}

#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    /// Names in small letters.
    pub headers: Vec<(String, String)>,
    /// Came along with the headers.
    rest: Vec<u8>,
    out: ChildStdout,
    child: Child,
    _body: Option<tempfile::NamedTempFile>,
}

fn curl() -> PathBuf {
    if cfg!(windows) {
        // Not by its name alone: Windows looks in the folder where the program runs first.
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        return PathBuf::from(root).join("System32").join("curl.exe");
    }
    let usual = ["/usr/bin/curl", "/bin/curl"].map(PathBuf::from);
    usual
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| "curl".into())
}

/// A text in the settings of curl.
fn quoted(text: &str) -> Option<String> {
    let safe = !text.contains(['\n', '\r', '\0']);
    safe.then(|| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")))
}

fn settings(ask: &Ask, body: Option<&std::path::Path>) -> Option<String> {
    let safe = ask.url.starts_with("https://");
    if !safe && !ask.url.starts_with("http://127.0.0.1:") {
        return None;
    }
    let mut all = vec![
        ("url", quoted(&ask.url)?),
        // Never to another address, whatever the answer says.
        ("max-redirs", "0".into()),
        ("proto", quoted(if safe { "=https" } else { "=http" })?),
        ("connect-timeout", "15".into()),
        ("user-agent", quoted("Savrion")?),
        ("header", quoted(&format!("Accept: {}", ask.accept))?),
        // Otherwise it asks first whether it may send a large body, and waits.
        ("header", quoted("Expect:")?),
    ];
    if let Some((name, before, key)) = ask.key {
        let line = format!("{name}: {before}{}", key.show());
        all.push(("header", quoted(&line)?));
    }
    if let Some(p) = ask.patience {
        all.push(("max-time", p.as_secs().max(1).to_string()));
    }
    if let Some(file) = body {
        all.push(("header", quoted("Content-Type: application/json")?));
        all.push((
            "data-binary",
            quoted(&format!("@{}", file.to_str()?.replace('\\', "/")))?,
        ));
    }
    if !safe {
        all.push(("noproxy", quoted("*")?));
    }
    let flags = "globoff\nsilent\ninclude\nno-buffer\nsuppress-connect-headers\n";
    let lines = all.iter().map(|(k, v)| format!("{k} = {v}\n"));
    Some(lines.chain([flags.to_string()]).collect())
}

pub async fn open(ask: Ask<'_>) -> Result<Answer, Fail> {
    let here = |e: std::io::Error| Fail::Here(format!("Savrion couldn’t send this. {e}"));
    let body = match &ask.body {
        Some(bytes) => {
            // Only this user can read it, and it's gone with the answer.
            let mut file = tempfile::Builder::new()
                .prefix("savrion-")
                .tempfile()
                .map_err(here)?;
            std::io::Write::write_all(&mut file, bytes).map_err(here)?;
            Some(file)
        }
        None => None,
    };
    let settings = settings(&ask, body.as_ref().map(|f| f.path()))
        .ok_or_else(|| Fail::Here("Savrion doesn’t send anything to such an address.".into()))?;
    let mut c = Command::new(curl());
    // Without the user's own settings of curl. That has to be the first word.
    c.args(["-q", "--config", "-"])
        // It would write down how to read what was said.
        .env_remove("SSLKEYLOGFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    let mut child = c.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Fail::Here(
            "The program curl isn’t on this computer. Savrion needs it to reach your services."
                .into(),
        ),
        _ => here(e),
    })?;
    let (Some(mut stdin), Some(mut out)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(Fail::Broken);
    };
    stdin.write_all(settings.as_bytes()).await.map_err(here)?;
    drop(stdin);
    let (mut all, mut part) = (vec![], vec![0; 1 << 14]);
    loop {
        while let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            let (status, headers) = head(&all[..end]).ok_or(Fail::Broken)?;
            all.drain(..end + 4);
            // "Go on" and the like come before the real answer.
            if status >= 200 {
                return Ok(Answer {
                    status,
                    headers,
                    rest: all,
                    out,
                    child,
                    _body: body,
                });
            }
        }
        if all.len() > 1 << 20 {
            return Err(Fail::TooLarge);
        }
        match out.read(&mut part).await {
            Ok(n @ 1..) => all.extend_from_slice(&part[..n]),
            _ => return Err(ended(&mut child).await.err().unwrap_or(Fail::Broken)),
        }
    }
}

fn head(bytes: &[u8]) -> Option<(u16, Vec<(String, String)>)> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.split("\r\n");
    let status = lines.next()?.strip_prefix("HTTP/")?.split(' ').nth(1)?;
    let headers = lines.filter_map(|l| l.split_once(':'));
    let headers = headers.map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().into()));
    Some((status.parse().ok()?, headers.collect()))
}

/// How curl ended: https://curl.se/docs/manpage.html, exit codes.
async fn ended(child: &mut Child) -> Result<(), Fail> {
    let code = child.wait().await.ok().and_then(|s| s.code());
    Err(match code {
        Some(0) => return Ok(()),
        Some(5..=7) => Fail::Away,
        Some(28) => Fail::Slow,
        Some(35 | 51 | 53 | 58..=60 | 64 | 66 | 77 | 80 | 82 | 83 | 90 | 91) => Fail::Unsafe,
        _ => Fail::Broken,
    })
}

impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(k, _)| k == name);
        found.map(|(_, v)| v.as_str())
    }

    /// The next piece. None: that was all of it.
    pub async fn next(&mut self) -> Result<Option<Vec<u8>>, Fail> {
        if !self.rest.is_empty() {
            return Ok(Some(std::mem::take(&mut self.rest)));
        }
        let mut part = vec![0; 1 << 15];
        match self.out.read(&mut part).await {
            Ok(0) => ended(&mut self.child).await.map(|()| None),
            Ok(n) => {
                part.truncate(n);
                Ok(Some(part))
            }
            Err(_) => Err(Fail::Broken),
        }
    }

    pub async fn all(mut self, most: usize) -> Result<Vec<u8>, Fail> {
        let mut all = vec![];
        while let Some(part) = self.next().await? {
            all.extend_from_slice(&part);
            if all.len() > most {
                return Err(Fail::TooLarge);
            }
        }
        Ok(all)
    }
}
