//! The browser tab of a task: a page of WebView2, and of WebKit on a Mac, that stands in our window, above the interface.
//! On which system it's there is one switch each: `computer::browser_tab`.
//!
//! It isn't made through Tauri. So the page has no command of ours, no `invoke`, no address such as `pic.localhost`, and it has a
//! folder and processes of its own, apart from the interface. The interface steers it with one command, `browser`, and hears of it
//! with the event `browser`. Everything that comes from a page is data of somebody else.

pub mod agent;
#[cfg(windows)]
mod ask;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(target_os = "macos", test))]
mod rules;
pub mod site;
#[cfg(windows)]
mod view;
#[cfg(target_os = "macos")]
mod webkit;

use crate::{link, place};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
#[cfg(any(windows, target_os = "macos"))]
use std::time::Duration;
use tauri::Manager;
#[cfg(target_os = "macos")]
use webkit as view;

/// Pixels of the window.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// How wide the whole interface is in the same pixels. WebKit doesn't count its zoom in them, so there the place is only known
    /// beside this.
    #[cfg(any(not(windows), test))]
    #[serde(default)]
    pub of: i32,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
#[cfg_attr(
    not(windows),
    expect(
        dead_code,
        reason = "The same requests deserialize everywhere, but only WebView2 reads all of them"
    )
)]
pub enum Do {
    /// An address on this computer, or else (`path`) an html file of the project. Makes the page when there is none.
    Open {
        url: Option<String>,
        path: Option<String>,
        at: Option<Area>,
        /// How far it was scrolled when it was given back.
        #[serde(default)]
        scroll: Option<(f64, f64)>,
    },
    /// Shows it there. None: out of sight, and after a while it's given back.
    Place {
        at: Option<Area>,
    },
    /// Out of the way for a moment, while something of ours lies over it. The page goes on.
    Aside {},
    Back {},
    Forward {},
    Reload {
        fresh: bool,
    },
    Stop {},
    Zoom {
        to: f64,
    },
    /// `light`, `dark`, or else what Windows says.
    Scheme {
        scheme: String,
    },
    Tools {},
    Find {},
    /// What it looks like now, as a `data:` address.
    Picture {},
    /// The last picture from before, and which page it was.
    Last {},
    /// Cookies and all else that pages of this project saved.
    Clear {},
    /// What can be pointed at, with its place.
    Marks {},
    /// The file and line of one of those.
    Where {
        sel: String,
        tag: String,
        words: String,
    },
    Scroll {
        x: f64,
        y: f64,
    },
    /// To a question of the page. `path`: where a download goes.
    Answer {
        id: u32,
        yes: bool,
        path: Option<String>,
    },
    Close {},
    /// What it is now, without making one. The interface takes over a page that the agent opened.
    Now {},
    /// Whether this system has the tab, and what of it is missing here. Not about a task.
    There {},
    /// The four below are only for the agent of the task: see `agent.rs`. It begins to use the page, which may be out of sight.
    #[serde(skip)]
    Use {
        id: String,
    },
    /// It's done for now. Out of sight, the page is given back after a while.
    #[serde(skip)]
    Rest {
        id: String,
    },
    /// `agent.js` with these words. It runs in the page, in a world of its own.
    #[serde(skip)]
    Tame {
        what: &'static str,
        at: String,
        text: String,
    },
    #[serde(skip)]
    Errors {},
    /// As `Picture`, in base64 and not larger than an agent can use.
    #[serde(skip)]
    Shot {},
}

/// A request can still be releasing a key when a reconnected window starts
/// another action on the same tab. Only the last matching Rest can put it away.
#[cfg(any(windows, target_os = "macos", test))]
#[derive(Default)]
struct PageUses(std::collections::HashSet<String>);

#[cfg(any(windows, target_os = "macos", test))]
impl PageUses {
    fn active(&self) -> bool {
        !self.0.is_empty()
    }

    fn begin(&mut self, id: String) -> bool {
        let first = !self.active();
        self.0.insert(id);
        first
    }

    fn finish(&mut self, id: &str) -> bool {
        self.0.remove(id) && !self.active()
    }
}

#[derive(Clone)]
pub struct Who {
    pub task: String,
    /// One for each project, so that no project sees the cookies of another one. `localhost` is the same site in all of them.
    #[cfg(any(windows, target_os = "macos"))]
    pub profile: String,
    pub top: PathBuf,
}

#[tauri::command]
pub async fn browser(
    app: tauri::AppHandle,
    task: String,
    project: String,
    what: Do,
) -> Result<Value, String> {
    if let Do::There {} = what {
        return Ok(there());
    }
    let who = person(&app, task, &project)?;
    if let Do::Last {} = what {
        return Ok(last(&who.task).unwrap_or(Value::Null));
    }
    run(app, who, what).await
}

/// What the interface doesn't offer, because WebKit has nothing for it or because it isn't built yet.
const LACKS: &[&str] = if cfg!(windows) {
    &[]
} else {
    &["find", "tools", "point"]
};

/// Null: no tab on this system. The interface then opens addresses in the user's own browser.
fn there() -> Value {
    match computer::browser_tab() {
        true => json!(LACKS),
        false => Value::Null,
    }
}

fn person(app: &tauri::AppHandle, task: String, project: &str) -> Result<Who, String> {
    let top = app
        .state::<link::Link>()
        .task_folder(&place::data(), &task)
        .ok_or("This task isn't there.")?;
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = project;
    Ok(Who {
        task,
        // The name of a profile has rules of its own.
        #[cfg(any(windows, target_os = "macos"))]
        profile: {
            let letters = project.chars().filter(char::is_ascii_alphanumeric);
            format!("p{}", letters.take(60).collect::<String>())
        },
        top,
    })
}

#[cfg(any(windows, target_os = "macos"))]
async fn run(app: tauri::AppHandle, who: Who, what: Do) -> Result<Value, String> {
    if !computer::browser_tab() {
        return Err("The browser tab isn't there on this system yet.".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let on = app.clone();
    app.run_on_main_thread(move || view::run(&on, who, what, tx))
        .map_err(|e| e.to_string())?;
    // A page that hangs never answers.
    match tokio::time::timeout(Duration::from_secs(20), rx).await {
        Ok(Ok(answer)) => answer,
        _ => Err("The page doesn't answer.".into()),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
async fn run(_: tauri::AppHandle, _: Who, _: Do) -> Result<Value, String> {
    Err("The browser tab isn't there on this system yet.".into())
}

/// A place in points of the window, where the whole interface is `width` points wide.
#[cfg(any(target_os = "macos", test))]
fn in_points(at: Area, width: f64) -> (f64, f64, f64, f64) {
    let k = match at.of {
        1.. => width / f64::from(at.of),
        _ => 1.0,
    };
    let [x, y, w, h] = [at.x, at.y, at.width, at.height].map(|n| f64::from(n) * k);
    (x, y, w, h)
}

/// Nothing of it stays above the window: the interface begins again, or has crashed.
/// `window`: only of the chats in that one.
pub fn out(app: &tauri::AppHandle, window: &str) {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let (on, window) = (app.clone(), window.to_owned());
        let _ = app.run_on_main_thread(move || view::out(&on, &window));
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (app, window);
}

/// On the thread of the windows: its chat is in another window now, so its page goes there too, out of sight until it's
/// asked for.
pub fn home(app: &tauri::AppHandle, task: &str) {
    #[cfg(any(windows, target_os = "macos"))]
    view::home(app, task);
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (app, task);
}

fn folder() -> PathBuf {
    place::data().join("browser")
}

/// The last picture of a page stays until it runs again, also after a restart.
fn last(task: &str) -> Option<Value> {
    let text = std::fs::read(folder().join("last").join(format!("{task}.json"))).ok()?;
    serde_json::from_slice(&text).ok()
}

#[cfg(any(windows, target_os = "macos"))]
fn keep_last(task: &str, what: &Value) {
    let dir = folder().join("last");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(format!("{task}.json")), what.to_string());
}

/// Pictures of tasks that weren't opened for a month.
#[cfg(any(windows, target_os = "macos"))]
fn sweep() {
    let month = Duration::from_secs(30 * 24 * 3600);
    let files = std::fs::read_dir(folder().join("last"));
    for f in files.into_iter().flatten().flatten() {
        let age = f.metadata().and_then(|m| m.modified()).ok();
        let age = age.and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > month) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// How long a page that nobody looks at stays in memory. `SAVRION_BROWSER_REST`, in milliseconds, is for tests.
#[cfg(any(windows, target_os = "macos"))]
fn rest() -> Duration {
    let own = std::env::var("SAVRION_BROWSER_REST").ok();
    own.and_then(|ms| ms.parse().ok())
        .map_or(Duration::from_secs(300), Duration::from_millis)
}

fn said(task: &str, mut what: Value) -> Value {
    what["task"] = json!(task);
    what
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_page_use_can_start_cleanup() {
        for (first, last) in [("old", "new"), ("new", "old")] {
            let mut uses = PageUses::default();
            assert!(!uses.finish("did-not-start"));
            assert!(uses.begin("old".into()));
            assert!(!uses.begin("new".into()));
            assert!(!uses.finish(first));
            assert!(!uses.finish(first));
            assert!(!uses.finish("did-not-start"));
            assert!(uses.active());
            assert!(uses.finish(last));
            assert!(!uses.active());
            assert!(!uses.finish(last));
        }
        let mut replacement = PageUses::default();
        assert!(replacement.begin("reconnected".into()));
        assert!(!replacement.finish("old"));
        assert!(replacement.active());
        assert!(replacement.finish("reconnected"));
    }

    #[test]
    fn page_use_markers_are_private() {
        for action in ["use", "rest"] {
            let value = json!({ "do": action, "id": "test" });
            assert!(serde_json::from_value::<Do>(value).is_err());
        }
        for action in ["tame", "errors", "shot"] {
            let value = json!({ "do": action, "what": "read", "at": "", "text": "" });
            assert!(serde_json::from_value::<Do>(value).is_err());
        }
    }

    #[test]
    fn a_place_follows_the_width_of_the_interface() {
        // As the interface says it: a window of 1200 points on a screen with two pixels for each, and text at 125%.
        let place = json!({ "x": 960, "y": 80, "width": 960, "height": 1200, "of": 1920 });
        let at: Area = serde_json::from_value(place).unwrap();
        assert_eq!(in_points(at, 1200.0), (600.0, 50.0, 600.0, 750.0));
        // Windows counts in pixels, and leaves it out.
        let place = json!({ "x": 5, "y": 6, "width": 7, "height": 8 });
        let at: Area = serde_json::from_value(place).unwrap();
        assert_eq!((at.of, in_points(at, 1200.0)), (0, (5.0, 6.0, 7.0, 8.0)));
    }

    #[test]
    fn a_system_without_the_tab_says_so() {
        assert_eq!(there().is_null(), !computer::browser_tab());
        assert!(!cfg!(windows) || there() == json!([]));
    }
}
