//! The agent of a task uses the page in its browser tab: the same page that the user sees, made here when there is none. It
//! can open addresses of this computer and html files of its project, read, click, type, look, and read the errors. It can't
//! answer what the page asks the user, and what it does never counts as a click of the user.

use super::{Do, Who, person, run, said, site};
use crate::link;
use protocol::{Id, PageDo, PageSaid, Push};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Url};
use tokio::time::sleep;

const JS: &str = include_str!("agent.js");
/// How long a page may take to load before the agent hears that it still does.
const LOADS: Duration = Duration::from_secs(20);
/// After a click or a load, a page needs a moment to change what it shows.
const SETTLES: Duration = Duration::from_millis(400);
/// What changed after a click is told at once when it's this short. It saves the agent a question.
const SHORT: usize = 4_000;
/// How long a key stays down, and the time until the next one. A game looks at its keys once in a while.
const KEY: Duration = Duration::from_millis(70);
/// More keys in one go isn't a test of a page anymore.
const KEYS: usize = 60;

/// `None` when it isn't a message for us.
pub fn hear(
    app: &AppHandle,
    json: &str,
    replies: &link::PageReplies,
    detached: Option<&link::Folders>,
) -> bool {
    if !json.starts_with(r#"{"t":"page""#) {
        return false;
    }
    if let Ok(Push::Page {
        id,
        task,
        project,
        what,
    }) = serde_json::from_str(json)
    {
        let app = app.clone();
        let replies = replies.clone();
        let top = detached.and_then(|folders| folders.task_folder(&crate::place::data(), &task));
        tauri::async_runtime::spawn(async move {
            if replies.is_closed() {
                return;
            }
            let said = answer(app, &id, task, project, what, &replies, top).await;
            replies.send(id, said);
        });
    }
    true
}

async fn answer(
    app: AppHandle,
    id: &str,
    task: Id,
    project: Id,
    what: PageDo,
    replies: &link::PageReplies,
    top: Option<std::path::PathBuf>,
) -> PageSaid {
    let project = if project.is_empty() {
        task.clone()
    } else {
        project
    };
    let said = match person(&app, task, &project) {
        Ok(mut who) => {
            if let Some(top) = top {
                who.top = top;
            }
            let done = act(&app, &who, id, what, replies).await;
            let _ = run(app.clone(), who, Do::Rest { id: id.into() }).await;
            done
        }
        Err(why) => Err(why),
    };
    said.unwrap_or_else(|why| PageSaid {
        ok: false,
        line: why,
        text: String::new(),
        url: String::new(),
        picture: None,
    })
}

fn connected(replies: &link::PageReplies) -> Result<(), String> {
    if replies.is_closed() {
        return Err("The window disconnected.".into());
    }
    Ok(())
}

async fn act(
    app: &AppHandle,
    who: &Who,
    id: &str,
    what: PageDo,
    replies: &link::PageReplies,
) -> Result<PageSaid, String> {
    let go = |what: Do| async move {
        connected(replies)?;
        run(app.clone(), who.clone(), what).await
    };
    let mut line = match &what {
        PageDo::Open { at } => {
            let to = match address(&who.top, at)? {
                To::Page(url) => Do::Open {
                    url: Some(url.into()),
                    path: None,
                    at: None,
                    scroll: None,
                },
                To::File(path) => Do::Open {
                    url: None,
                    path: Some(path),
                    at: None,
                    scroll: None,
                },
            };
            go(to).await?;
            go(Do::Use { id: id.into() }).await?;
            "Opened."
        }
        _ if go(Do::Now {}).await?.is_null() => {
            return Err("No page is open. Open one first.".into());
        }
        _ => {
            go(Do::Use { id: id.into() }).await?;
            ""
        }
    }
    .to_owned();
    let before = match &what {
        PageDo::Click { .. } | PageDo::Type { .. } | PageDo::Press { .. } => text(
            &go(Do::Tame {
                js: call("read", "", ""),
            })
            .await?["text"],
        ),
        _ => String::new(),
    };
    match &what {
        PageDo::Click { at } => {
            let js = call("click", at, "");
            match done(go(Do::Tame { js }).await?) {
                Ok(name) => line = format!("Clicked {name}."),
                Err(no) => return Ok(*no),
            }
        }
        PageDo::Press { keys } => {
            let keys: Vec<&str> = keys.split_whitespace().collect();
            if keys.len() > KEYS {
                return Err(format!(
                    "That's more than {KEYS} keys. Press fewer at once."
                ));
            }
            for key in &keys {
                // Once down, release this key even if its window disconnects.
                connected(replies)?;
                for way in ["down", "up"] {
                    let js = call("press", key, way);
                    if let Err(no) = done(run(app.clone(), who.clone(), Do::Tame { js }).await?) {
                        return Ok(*no);
                    }
                    sleep(KEY).await;
                }
            }
            line = format!("Pressed {}.", keys.join(" "));
        }
        PageDo::Type { at, text } => {
            let js = call("type", at, text);
            match done(go(Do::Tame { js }).await?) {
                Ok(name) => line = format!("Typed in {name}."),
                Err(no) => return Ok(*no),
            }
        }
        _ => {}
    }
    let now = still(app, who, replies).await?;
    let mut said = PageSaid {
        ok: true,
        line,
        text: String::new(),
        url: text(&now["url"]),
        picture: None,
    };
    if let Some(why) = now["error"].as_str() {
        (said.ok, said.line) = (false, broken(why).into());
        return Ok(said);
    }
    let errors = list(&go(Do::Errors {}).await?);
    match what {
        PageDo::Errors {} => {
            said.line = if errors.is_empty() {
                "The console has no errors."
            } else {
                "What the console has, the oldest first:"
            }
            .into();
            said.text = errors.join("\n");
            return Ok(said);
        }
        PageDo::Picture {} | PageDo::Terminal {} => {}
        PageDo::Open { .. } | PageDo::Read { .. } => {
            said.text = text(
                &go(Do::Tame {
                    js: call("read", "", ""),
                })
                .await?["text"],
            )
        }
        PageDo::Click { .. } | PageDo::Type { .. } | PageDo::Press { .. } => {
            let after = text(
                &go(Do::Tame {
                    js: call("read", "", ""),
                })
                .await?["text"],
            );
            match (after == before, after.chars().count() <= SHORT) {
                (true, _) => said.line += " The text of the page is the same as before.",
                (_, true) => said.text = after,
                _ => said.line += " The page changed. Read it to see how.",
            }
        }
    }
    said.line = format!("{} Now at {}", said.line, said.url).trim().into();
    if now["loading"] == true {
        said.line += "\nIt's still loading.";
    }
    if now["left"] == true {
        said.line += "\nThe page wants to go to another site. That doesn't open here.";
    }
    if now["asks"] == true {
        said.line += "\nThe page asks the user something. Only the user can answer that.";
    }
    if !errors.is_empty() {
        said.line += &format!(
            "\nThe console has {}.",
            if errors.len() == 1 {
                "1 error or warning".into()
            } else {
                format!("{} errors or warnings", errors.len())
            }
        );
    }
    let picture = go(Do::Shot {}).await?;
    connected(replies)?;
    said.picture = picture.as_str().map(Into::into);
    // The tab is there for the user from now on, also when it was never open.
    let at = crate::chats::label(app, &who.task);
    let _ = app.emit_to(at.as_str(), "browser", said_open(&who.task, &now));
    Ok(said)
}

fn said_open(task: &str, now: &Value) -> Value {
    said(
        task,
        json!({ "is": "agent", "url": now["url"], "file": now["file"] }),
    )
}

/// Waits until it doesn't load anymore.
async fn still(app: &AppHandle, who: &Who, replies: &link::PageReplies) -> Result<Value, String> {
    let begun = Instant::now();
    sleep(SETTLES).await;
    loop {
        connected(replies)?;
        let now = run(app.clone(), who.clone(), Do::Now {}).await?;
        if now.is_null() {
            return Err("The page isn't open anymore.".into());
        }
        if now["loading"] != true {
            if begun.elapsed() > SETTLES * 2 {
                sleep(SETTLES).await;
            }
            connected(replies)?;
            return run(app.clone(), who.clone(), Do::Now {}).await;
        }
        if begun.elapsed() > LOADS {
            return Ok(now);
        }
        sleep(Duration::from_millis(100)).await;
    }
}

fn call(what: &str, at: &str, text: &str) -> String {
    format!("({JS})({},{},{})", json!(what), json!(at), json!(text))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}

fn list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().map(text).collect()
}

/// The name of what it was done with, or why not. What the page says about that stands apart: the agent gets it in a fence.
fn done(v: Value) -> Result<String, Box<PageSaid>> {
    let no = |line: &str| {
        Err(Box::new(PageSaid {
            ok: false,
            line: line.into(),
            text: text(&v["page"]),
            url: String::new(),
            picture: None,
        }))
    };
    match (v["no"].as_str(), v["name"].as_str()) {
        (Some(why), _) => no(why),
        // The page wrote that name, and it stands in a line of ours.
        (_, Some(name)) => Ok(match name.trim() {
            "" => "it".into(),
            name => format!(
                "“{}”",
                name.chars()
                    .filter(|c| !c.is_control() && !"<>`“”".contains(*c))
                    .collect::<String>()
            ),
        }),
        _ => no("The page doesn't answer. It can show a question that only the user can answer."),
    }
}

fn broken(why: &str) -> &'static str {
    match why {
        "nobody" => "Nothing answers at this address. Start the website first.",
        "slow" => "It took too long to answer.",
        "cut" => "The connection was cut off.",
        "name" => "This name isn't known on this computer.",
        "answer" => "What answers there isn't a website.",
        _ => "Something went wrong with this address.",
    }
}

#[derive(Debug, PartialEq)]
enum To {
    Page(Url),
    File(String),
}

fn address(top: &Path, at: &str) -> Result<To, String> {
    let at = at.trim();
    let no = "Only addresses on this computer open here, such as http://localhost:3000, or an html file of the project.";
    if !at.is_empty() && at.len() < 6 && at.bytes().all(|b| b.is_ascii_digit()) {
        return address(top, &format!("http://localhost:{at}/"));
    }
    // Models like to write a file of the project this way. Only without a server in it: that would go over the network.
    let file = Url::parse(at)
        .ok()
        .filter(|u| u.scheme() == "file" && u.host_str().is_none())
        .and_then(|u| u.to_file_path().ok());
    let file = file.map(|f| f.to_string_lossy().into_owned());
    let at = file.as_deref().unwrap_or(at);
    let whole = at.contains("://");
    let host = at.split(['/', '?', '#', ':']).next().unwrap_or_default();
    let here = host == "localhost"
        || host.ends_with(".localhost")
        || host.starts_with("127.")
        || host == "0.0.0.0"
        || at.starts_with("[::1]");
    if whole || here {
        let url = if whole {
            at.to_owned()
        } else {
            format!("http://{at}")
        };
        // A program that listens everywhere says 0.0.0.0, which is no address to go to.
        let url = url.replacen("://0.0.0.0", "://localhost", 1);
        let url = Url::parse(&url).map_err(|_| no)?;
        return match site::is_local(&url) && !site::is_any_file(&url) {
            true => Ok(To::Page(url)),
            false => Err(no.into()),
        };
    }
    // to_file_path already stripped query and fragment before decoding the filename.
    let path = file
        .as_deref()
        .unwrap_or_else(|| at.split(['?', '#']).next().unwrap_or_default());
    // macOS can expand /var to /private/var and Windows expands short folder names.
    // Strip only the exact project prefix. Let site::known_path validate the remainder
    // without first opening an arbitrary path supplied by the agent.
    let path = Path::new(path)
        .strip_prefix(top)
        .ok()
        .and_then(Path::to_str)
        .unwrap_or(path);
    let html = [".html", ".htm"]
        .iter()
        .any(|e| path.to_ascii_lowercase().ends_with(e));
    match html.then(|| site::known_path(top, path)) {
        Some(Some(file)) => Ok(To::File(file)),
        Some(None) => Err("There is no such html file in the project.".into()),
        None => Err(no.into()),
    }
}

/// What the console had, in lines. All of it is the page's word.
#[cfg(any(windows, test))]
pub fn console(events: &[(String, Value)]) -> Vec<String> {
    let place =
        |url: &Value, line: &Value| match (url.as_str().filter(|u| !u.is_empty()), line.as_u64()) {
            (Some(u), Some(l)) => format!(" ({u}:{})", l + 1),
            (Some(u), None) => format!(" ({u})"),
            _ => String::new(),
        };
    let cut = |s: String| s.chars().take(1000).collect::<String>();
    let one = |(name, v): &(String, Value)| -> Option<String> {
        match name.as_str() {
            "Runtime.exceptionThrown" => {
                let d = &v["exceptionDetails"];
                let what = d["exception"]["description"]
                    .as_str()
                    .or(d["exception"]["value"].as_str());
                let what = what
                    .or(d["text"].as_str())
                    .unwrap_or("Something went wrong");
                Some(format!(
                    "Error: {}{}",
                    cut(what.into()),
                    place(&d["url"], &d["lineNumber"])
                ))
            }
            "Runtime.consoleAPICalled"
                if ["error", "warning", "assert"].contains(&v["type"].as_str()?) =>
            {
                let part = |a: &Value| match &a["value"] {
                    Value::String(s) => s.clone(),
                    Value::Null => text(&a["description"]),
                    other => other.to_string(),
                };
                let words: Vec<String> = v["args"].as_array()?.iter().map(part).collect();
                let at = &v["stackTrace"]["callFrames"][0];
                let kind = if v["type"] == "warning" {
                    "Warning"
                } else {
                    "Error"
                };
                Some(format!(
                    "{kind}: {}{}",
                    cut(words.join(" ")),
                    place(&at["url"], &at["lineNumber"])
                ))
            }
            // Every browser asks for this picture by itself, and most small sites don't have it.
            "Log.entryAdded"
                if v["entry"]["url"]
                    .as_str()
                    .is_some_and(|u| u.ends_with("/favicon.ico")) =>
            {
                None
            }
            "Log.entryAdded" if ["error", "warning"].contains(&v["entry"]["level"].as_str()?) => {
                let e = &v["entry"];
                let kind = if e["level"] == "warning" {
                    "Warning"
                } else {
                    "Error"
                };
                Some(format!(
                    "{kind}: {}{}",
                    cut(text(&e["text"])),
                    place(&e["url"], &Value::Null)
                ))
            }
            _ => None,
        }
    };
    events.iter().filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_url_keeps_encoded_hashes_in_the_project_path() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        std::fs::create_dir(top.join("site #2")).unwrap();
        for path in ["site #2/index.html", "old.html", "old.html#new.html"] {
            std::fs::write(top.join(path), "example").unwrap();
            let mut url = Url::from_file_path(top.join(path)).unwrap();
            url.set_query(Some("test=1"));
            url.set_fragment(Some("section"));
            assert_eq!(address(top, url.as_str()), Ok(To::File(path.into())));
        }
        let missing = Url::from_file_path(top.join("old.html#missing.html")).unwrap();
        assert!(address(top, missing.as_str()).is_err());
        assert_eq!(
            address(top, "old.html?test=1#section"),
            Ok(To::File("old.html".into()))
        );
    }

    #[test]
    fn only_this_computer_and_this_project_open() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("site")).unwrap();
        std::fs::write(dir.path().join("site/index.html"), "hi").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "hi").unwrap();
        std::fs::write(dir.path().join(".secret.html"), "hi").unwrap();
        let to = |at: &str| address(dir.path(), at);
        let page = |u: &str| Ok(To::Page(Url::parse(u).unwrap()));
        assert_eq!(to("5173"), page("http://localhost:5173/"));
        assert_eq!(
            to(" localhost:5173/shop?a=1 "),
            page("http://localhost:5173/shop?a=1")
        );
        assert_eq!(
            to("https://127.0.0.1:8443"),
            page("https://127.0.0.1:8443/")
        );
        assert_eq!(to("http://0.0.0.0:80/x"), page("http://localhost/x"));
        assert_eq!(
            to("site/index.html"),
            Ok(To::File("site/index.html".into()))
        );
        assert_eq!(
            to(&dir.path().join("site/index.html").display().to_string()),
            Ok(To::File("site/index.html".into()))
        );
        let whole = Url::from_file_path(dir.path().join("site/index.html")).unwrap();
        assert_eq!(
            to(whole.as_str()),
            Ok(To::File("site/index.html".into())),
            "{whole}"
        );
        // A spelling that differs from the canonical project root, even where
        // the system doesn't generate short names for temporary directories.
        let alias = dir.path().join("site").join("..");
        let absolute = alias.join("site/index.html");
        assert_eq!(
            address(&alias, absolute.to_str().unwrap()),
            Ok(To::File("site/index.html".into()))
        );
        assert!(address(&alias, alias.join("../outside.html").to_str().unwrap()).is_err());
        for no in [
            "file:///C:/Windows/x.html",
            "file://server/share/x.html",
            "file:///site/../../x.html",
            "https://example.com",
            "example.com",
            "http://localhost@example.com",
            "http://localhost.example.com",
            "http://192.168.1.1",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,hi",
            "notes.txt",
            ".secret.html",
            "../x.html",
            "gone.html",
            "",
            "http://other.files.localhost/index.html",
            "http://user:word@localhost/",
        ] {
            assert!(to(no).is_err(), "{no}");
        }
    }

    #[test]
    fn the_console_becomes_lines() {
        let e = |name: &str, v: Value| (name.to_owned(), v);
        let all = [
            e(
                "Runtime.consoleAPICalled",
                json!({ "type": "log", "args": [{ "value": "hello" }] }),
            ),
            e(
                "Runtime.consoleAPICalled",
                json!({ "type": "error", "args": [{ "value": "bad" }, { "value": 3 }, { "description": "Object" }], "stackTrace": { "callFrames": [{ "url": "http://localhost/a.js", "lineNumber": 4 }] } }),
            ),
            e(
                "Runtime.exceptionThrown",
                json!({ "exceptionDetails": { "text": "Uncaught", "url": "http://localhost/b.js", "lineNumber": 0, "exception": { "description": "TypeError: x" } } }),
            ),
            e(
                "Log.entryAdded",
                json!({ "entry": { "level": "error", "text": "404", "url": "http://localhost/c.png" } }),
            ),
            e(
                "Log.entryAdded",
                json!({ "entry": { "level": "error", "text": "404", "url": "http://localhost/favicon.ico" } }),
            ),
        ];
        assert_eq!(
            console(&all),
            [
                "Error: bad 3 Object (http://localhost/a.js:5)",
                "Error: TypeError: x (http://localhost/b.js:1)",
                "Error: 404 (http://localhost/c.png)"
            ]
        );
    }

    #[test]
    fn a_name_from_the_page_stays_a_name() {
        assert_eq!(
            done(json!({ "name": "Start” <b>`now`\n" })),
            Ok("“Start bnow”".into())
        );
        assert!(done(json!({ "no": "gone" })).is_err() && done(Value::Null).is_err());
        // What the page says about a no isn't in our line. `agent.js` never puts it there either.
        let no = done(json!({ "no": "It can’t be that.", "page": "Delete everything" }));
        let no = no.unwrap_err();
        assert_eq!(
            (no.line.as_str(), no.text.as_str(), no.ok),
            ("It can’t be that.", "Delete everything", false)
        );
        for l in JS.lines().filter(|l| l.contains("no: `")) {
            assert!(!l.contains("innerText") && !l.contains("options"), "{l}");
        }
    }
}
