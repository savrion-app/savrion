//! The page itself, with WebKit: what Mac and Linux share. The view, and every call to it, is in `mac.rs`. Everything here runs
//! on the thread of the window. What a page may do is in `rules.rs`, and `view.rs` is the same for WebView2.
//!
//! Never hold `STATE` while calling the view: many of its calls call us back at once.

#[cfg(target_os = "linux")]
use super::linux as native;
#[cfg(target_os = "macos")]
use super::mac as native;
use super::rules::{self, Go, Wish};
use super::{Area, Do, Who, agent, keep_last, rest, said, site, sweep};
use crate::files;
use native::{Asked, Dialog, Page, Waiting};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

type Said<T> = Result<T, String>;
type Reply = oneshot::Sender<Said<Value>>;
type Then = Box<dyn FnOnce(Value)>;

/// So long a page that only the agent uses goes on drawing after each use.
const GOES_ON: Duration = Duration::from_secs(20);
/// What the scripts below call the console of the page among themselves.
const EVENT: &str = "savrion-console";
/// As long as WebView2 gets for the same.
const QUICK: Duration = Duration::from_secs(3);
const SLOW: Duration = Duration::from_secs(5);
/// Agents shrink a picture that is larger than this, or refuse it.
const LARGEST: f64 = 1568.0;

/// Runs in a world of its own, in the page itself and in no frame.
pub fn own_script() -> String {
    let (page, agent) = (include_str!("page.js"), include_str!("agent.js"));
    format!("({page})({agent}\n, {})", json!(EVENT))
}

/// Runs in the world of the page, to hear its console.
pub fn page_script() -> String {
    format!("({})({})", include_str!("console.js"), json!(EVENT))
}

struct View {
    page: Page,
    top: PathBuf,
    /// The folder of the html file that was opened, from the top.
    base: String,
    /// What the page is now, as it has it itself. Not where it's on its way to.
    here: String,
    /// Where it went last. When that fails, the user sees this address.
    went: String,
    /// None: out of sight.
    at: Option<Area>,
    /// Counts every time it's shown or hidden, so that an old timer does nothing.
    turn: u64,
    /// The agent uses it at this moment. Then nothing counts as a click of the user, also when there was one just before.
    uses: super::PageUses,
    /// Meanwhile the page wanted to go to another site.
    left: bool,
    loading: bool,
    error: Option<&'static str>,
    /// Where to scroll to after the next load.
    scroll: Option<(f64, f64)>,
    asked: HashMap<u32, Asked>,
    /// An `alert` or `confirm` of the page. It waits until the user looks at the page, as on Windows.
    dialogs: VecDeque<Dialog>,
    /// The window shows one now.
    talks: Option<native::Shown>,
    // ---------- `page.js`
    waits: Option<Waiting>,
    questions: VecDeque<(u32, String)>,
    answers: HashMap<u32, Then>,
}

struct State {
    views: HashMap<String, View>,
    next: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { views: HashMap::new(), next: 0 });
}

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(f)
}

fn view<T>(task: &str, f: impl FnOnce(&mut View) -> T) -> Option<T> {
    state(|s| s.views.get_mut(task).map(f))
}

fn number() -> u32 {
    state(|s| {
        s.next += 1;
        s.next
    })
}

fn tell(app: &AppHandle, task: &str, what: Value) {
    // The window in which its chat is.
    let at = crate::chats::label(app, task);
    let _ = app.emit_to(at.as_str(), "browser", said(task, what));
}

pub fn run(app: &AppHandle, who: Who, what: Do, reply: Reply) {
    let there = state(|s| s.views.contains_key(&who.task));
    if !there {
        if !matches!(what, Do::Open { .. }) {
            return drop(reply.send(Ok(Value::Null)));
        }
        if let Err(e) = make(app, &who) {
            return drop(reply.send(Err(format!("The browser can't start: {e}"))));
        }
    }
    act(app, who, what, reply);
}

fn make(app: &AppHandle, who: &Who) -> Said<()> {
    if state(|s| s.views.is_empty()) {
        sweep();
    }
    let page = Page::new(app, &who.task, &who.profile)?;
    let new = View {
        page,
        top: who.top.clone(),
        base: String::new(),
        here: String::new(),
        went: String::new(),
        at: None,
        turn: 0,
        uses: super::PageUses::default(),
        left: false,
        loading: false,
        error: None,
        scroll: None,
        asked: HashMap::new(),
        dialogs: VecDeque::new(),
        talks: None,
        waits: None,
        questions: VecDeque::new(),
        answers: HashMap::new(),
    };
    state(|s| s.views.insert(who.task.clone(), new));
    Ok(())
}

// ---------- where it may go

/// The view asks before it goes anywhere, also for a frame and for each address that it's sent on to.
pub fn goes(app: &AppHandle, task: &str, w: Wish) -> Go {
    let go = would(task, w);
    if go == Go::Leaves {
        leave(app, task, w.url, w.clicked);
    }
    go
}

/// The same, while nothing happens yet.
pub fn would(task: &str, w: Wish) -> Go {
    match view(task, |v| v.here.starts_with(rules::FILES)) {
        Some(from_file) => rules::goes(task, Wish { from_file, ..w }),
        None => Go::No,
    }
}

/// The page wants to go to another site, which never opens here. After a click it opens in the user's own browser. From a file
/// of the project, or without a click, the user sees the whole address first: it could carry something along.
fn leave(app: &AppHandle, task: &str, url: &str, clicked: bool) {
    let Ok(to) = Url::parse(url) else { return };
    let Some((here, agent)) = view(task, |v| {
        v.left = true;
        (v.here.clone(), v.uses.active())
    }) else {
        return;
    };
    let file = here.is_empty() || here.starts_with(rules::FILES);
    if !clicked || agent || file {
        return tell(app, task, json!({ "is": "leaves", "url": to.as_str() }));
    }
    if crate::seam(&format!("open {to}")).is_none() {
        let _ = app.opener().open_url(to.as_str(), None::<&str>);
    }
}

/// A new page is on its way.
pub fn starts(app: &AppHandle, task: &str, url: String) {
    view(task, |v| (v.loading, v.error, v.went) = (true, None, url));
    // A question of the page before is nothing for this one.
    refuse(app, task);
    show_state(app, task);
}

pub fn sent_on(task: &str, url: String) {
    view(task, |v| v.went = url);
}

/// It takes the place of the one before. What that one still had to answer never comes.
pub fn came(app: &AppHandle, task: &str, url: String) {
    let lost = view(task, |v| {
        v.here = url;
        v.waits = None;
        v.questions.clear();
        std::mem::take(&mut v.answers)
    });
    for then in lost.into_iter().flat_map(HashMap::into_values) {
        then(Value::Null);
    }
    show_state(app, task);
}

pub fn loaded(app: &AppHandle, task: &str) {
    let to = view(task, |v| {
        v.loading = false;
        v.scroll.take()
    });
    if let Some(Some((x, y))) = to {
        question(app, task, "to", json!([x, y]), QUICK, |_| {});
    }
    show_state(app, task);
}

/// `why`: None when it was stopped. Then the page from before stays.
pub fn failed(app: &AppHandle, task: &str, why: Option<&'static str>) {
    view(task, |v| (v.loading, v.error) = (false, why));
    show_state(app, task);
}

/// Its process is gone.
pub fn crashed(app: &AppHandle, task: &str) {
    // Not while WebKit is telling us about it.
    let (a, id) = (app.clone(), task.to_owned());
    later(app, Duration::ZERO, move || close(&a, &id, "crashed"));
}

pub fn stuck(app: &AppHandle, task: &str) {
    tell(app, task, json!({ "is": "stuck" }));
}

/// The address, the title or the history is another one.
pub fn changed(app: &AppHandle, task: &str) {
    show_state(app, task);
}

/// A file of the project, for the page. `main`: it's the page itself and not a part of it.
pub fn file(
    task: &str,
    asked: &str,
    main: bool,
    method: &str,
    range: Option<&str>,
) -> site::Answer {
    let Some((here, top, base)) = view(task, |v| (v.here.clone(), v.top.clone(), v.base.clone()))
    else {
        return site::nothing();
    };
    match rules::gives(task, asked, &here, main, method) {
        Some(url) => site::answer(&top, &base, url.path(), range),
        None => site::nothing(),
    }
}

/// A key while the page has the keyboard. True: it was for Savrion.
pub fn key(app: &AppHandle, task: &str, key: &str, held: Held) -> bool {
    let Held {
        main,
        ctrl,
        alt,
        shift,
    } = held;
    let Some(name) = rules::ours(key, main, ctrl, alt, shift) else {
        return false;
    };
    focus_ours(app, task);
    // The interface knows Cmd by the name that a Mac gives it.
    let (ctrl, meta) = (ctrl || !cfg!(target_os = "macos") && main, main);
    let meta = meta && cfg!(target_os = "macos");
    tell(
        app,
        task,
        json!({ "is": "key", "key": name, "ctrl": ctrl, "alt": alt, "shift": shift, "meta": meta }),
    );
    true
}

#[derive(Clone, Copy)]
pub struct Held {
    /// Cmd on a Mac, and Ctrl elsewhere.
    pub main: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

fn focus_ours(app: &AppHandle, task: &str) {
    if let Some(w) = app.get_webview_window(&crate::chats::label(app, task)) {
        let _ = w.as_ref().set_focus();
    }
}

// ---------- what it asks

/// `what`: one of the words that the interface has a sentence for. One question of each kind at a time, so that a page can't flood
/// it: the next one is a no.
pub fn wants(
    app: &AppHandle,
    task: &str,
    what: &'static str,
    from: &str,
    more: Value,
    asked: Asked,
) {
    let mut asked = Some(asked);
    let n = number();
    view(task, |v| {
        if !v.asked.values().any(|a| a.what() == what)
            && let Some(asked) = asked.take()
        {
            v.asked.insert(n, asked);
        }
    });
    if let Some(no) = asked {
        return no.answer(false, None);
    }
    let mut line = json!({ "is": "asks", "id": n, "what": what, "from": rules::outside(from) });
    if let (Some(line), Value::Object(more)) = (line.as_object_mut(), more) {
        line.extend(more);
    }
    tell(app, task, line);
}

/// A download came to its end.
pub fn saved(app: &AppHandle, task: &str, ok: bool, name: &str, path: &str) {
    tell(
        app,
        task,
        json!({ "is": "saved", "ok": ok, "name": name, "path": path }),
    );
}

/// Every question of the page that is gone, except a download: that goes on while another page loads.
fn refuse(app: &AppHandle, task: &str) {
    let gone = view(task, |v| {
        let all = std::mem::take(&mut v.asked);
        let (keep, gone): (HashMap<_, _>, HashMap<_, _>) =
            all.into_iter().partition(|(_, a)| a.what() == "save");
        v.asked = keep;
        gone
    });
    for (n, a) in gone.into_iter().flatten() {
        a.answer(false, None);
        tell(app, task, json!({ "is": "over", "id": n }));
    }
}

/// The page shows an `alert`, a `confirm` or a `prompt`, and stands still until it's answered.
pub fn says(app: &AppHandle, task: &str, dialog: Dialog) {
    let mut dialog = Some(dialog);
    view(task, |v| v.dialogs.extend(dialog.take()));
    match dialog {
        Some(d) => d.answer(false, None),
        None => talk(app, task),
    }
}

/// Shows the next one, as soon as the user looks at the page.
fn talk(app: &AppHandle, task: &str) {
    let next = view(task, |v| match v.talks.is_none() && v.at.is_some() {
        true => v.dialogs.pop_front(),
        false => None,
    });
    let Some(dialog) = next.flatten() else {
        return;
    };
    // Tests never show one.
    if crate::seam(&format!("dialog {}", dialog.text())).is_some() {
        return dialog.answer(false, None);
    }
    let Some(window) = app.get_webview_window(&crate::chats::label(app, task)) else {
        return dialog.answer(false, None);
    };
    let (a, id) = (app.clone(), task.to_owned());
    let shown = dialog.show(&window, move || {
        view(&id, |v| v.talks = None);
        let (b, id) = (a.clone(), id.clone());
        later(&a, Duration::ZERO, move || talk(&b, &id));
    });
    view(task, |v| v.talks = shown);
}

// ---------- what it shows

fn now(task: &str) -> Option<Value> {
    let (page, went, loading, error, asks, left) = view(task, |v| {
        (
            v.page.clone(),
            v.went.clone(),
            v.loading,
            v.error,
            !v.asked.is_empty() || !v.dialogs.is_empty() || v.talks.is_some(),
            v.left,
        )
    })?;
    let url = match error {
        Some(_) => went,
        None => page.url(),
    };
    let url = match url.as_str() {
        "" => "about:blank".into(),
        url => rules::outside(url),
    };
    let file = Url::parse(&url).ok().filter(|u| site::is_file(task, u));
    let file = file.and_then(|u| files::decode(u.path().trim_start_matches('/')));
    let (back, forward) = page.history();
    Some(
        json!({ "is": "page", "url": url, "file": file, "title": page.title(), "loading": loading, "error": error, "back": back, "forward": forward, "asks": asks, "left": left }),
    )
}

fn show_state(app: &AppHandle, task: &str) {
    if let Some(n) = now(task) {
        tell(app, task, n);
    }
}

// ---------- what the interface asks

fn act(app: &AppHandle, who: Who, what: Do, reply: Reply) {
    let task = who.task.as_str();
    let Some(page) = view(task, |v| v.page.clone()) else {
        return drop(reply.send(Ok(Value::Null)));
    };
    match what {
        Do::Open {
            url,
            path,
            at,
            scroll,
        } => {
            let to = match (&url, &path) {
                (Some(u), _) => Url::parse(u).ok().map(|u| rules::inside(&u)),
                (_, Some(p)) => site::address(task, p).map(|u| rules::inside(&u)),
                _ => None,
            };
            let Some(to) = to.filter(|u| rules::may_go(task, u.as_str())) else {
                // Nothing was ever open in it, so nothing of it stays.
                if view(task, |v| v.went.is_empty()) == Some(true) {
                    close(app, task, "rests");
                }
                let why = "This address isn't on this computer.";
                return drop(reply.send(Err(why.into())));
            };
            if to.scheme() == rules::FILES {
                let path = files::decode(to.path()).unwrap_or_default();
                let base = path.trim_matches('/').rsplit_once('/');
                let base = base.map_or("", |(b, _)| b).to_owned();
                view(task, |v| v.base = base);
            }
            view(task, |v| {
                // A chat can have got another folder since.
                (v.scroll, v.top) = (scroll, who.top.clone());
                // WebKit says it a moment later, and the agent must not take the old page for the new one.
                (v.loading, v.error, v.went) = (true, None, to.to_string());
            });
            if at.is_some() {
                show(app, task, at);
            }
            page.go(&to);
        }
        Do::Place { at } => show(app, task, at),
        Do::Aside {} => page.aside(),
        Do::Back {} => page.back(),
        Do::Forward {} => page.forward(),
        Do::Reload { fresh } => page.reload(fresh),
        Do::Stop {} => {
            page.stop();
            failed(app, task, None);
        }
        Do::Zoom { to } => page.zoom(to.clamp(0.25, 5.0)),
        Do::Scheme { scheme } => page.scheme(&scheme),
        Do::Picture {} => {
            // A page that is out of sight draws nothing, so it draws beside the window for a moment.
            let hidden = view(task, |v| v.at.is_none()) == Some(true);
            if hidden {
                page.draws(true);
            }
            let (id, p) = (who.task.clone(), page.clone());
            return page.shoot(0.88, None, move |picture| {
                if hidden && view(&id, |v| v.at.is_none() && !v.uses.active()) == Some(true) {
                    p.draws(false);
                }
                let _ = reply.send(Ok(json!(picture.map(address_of))));
            });
        }
        Do::Clear {} => return page.clear(move || drop(reply.send(Ok(Value::Null)))),
        Do::Scroll { x, y } => {
            return question(app, task, "by", json!([x, y]), QUICK, move |v| {
                let _ = reply.send(Ok(v));
            });
        }
        Do::Answer { id, yes, path } => {
            if let Some(Some(a)) = view(task, |v| v.asked.remove(&id)) {
                a.answer(yes, path.as_deref());
            }
        }
        Do::Close {} => close(app, task, "rests"),
        Do::Now {} => return drop(reply.send(Ok(now(task).unwrap_or(Value::Null)))),
        Do::Use { id } => {
            // A page that nobody sees has to draw, or half of it stands still.
            let first = view(task, |v| {
                let first = v.uses.begin(id);
                if first {
                    v.turn += 1;
                    v.left = false;
                }
                first
            });
            if first == Some(true) {
                page.draws(true);
                page.awake(true);
            }
        }
        Do::Rest { id } => {
            let turn = view(task, |v| {
                if !v.uses.finish(&id) {
                    return None;
                }
                v.turn += 1;
                Some((v.turn, v.at.is_none()))
            });
            if let Some(Some((turn, hidden))) = turn {
                page.awake(false);
                let (a, id) = (app.clone(), who.task.clone());
                if hidden {
                    later(app, GOES_ON, move || {
                        if view(&id, |v| v.turn == turn) == Some(true) {
                            put_away(&a, &id, turn);
                        }
                    });
                }
            }
        }
        Do::Tame { what, at, text } => {
            return question(
                app,
                task,
                "agent",
                json!([what, at, text]),
                SLOW,
                move |v| {
                    let _ = reply.send(Ok(v));
                },
            );
        }
        Do::Errors {} => {
            return question(app, task, "errors", json!([]), QUICK, move |v| {
                let all: Vec<(String, Value)> = serde_json::from_value(v).unwrap_or_default();
                let lines = agent::console(&all).into_iter();
                let lines: Vec<String> = lines.map(|l| rules::outside(&l)).collect();
                let _ = reply.send(Ok(json!(lines)));
            });
        }
        Do::Shot {} => {
            return page.shoot(0.8, Some(LARGEST), move |p| {
                let _ = reply.send(Ok(json!(p)));
            });
        }
        // The interface doesn't offer these here (`LACKS` in browser.rs).
        Do::Tools {} | Do::Find {} | Do::Marks {} | Do::Where { .. } => {
            return drop(reply.send(Err("The browser tab can't do this here yet.".into())));
        }
        Do::Last {} | Do::There {} => {}
    }
    let _ = reply.send(Ok(Value::Null));
}

fn address_of(jpeg: String) -> String {
    format!("data:image/jpeg;base64,{jpeg}")
}

fn show(app: &AppHandle, task: &str, at: Option<Area>) {
    let at = at.filter(|a| a.width > 0 && a.height > 0);
    let Some((was, page, turn)) = view(task, |v| {
        let was = std::mem::replace(&mut v.at, at);
        // Put away twice is the same as once: the time goes on from the first.
        if at.is_some() || was.is_some() {
            v.turn += 1;
        }
        (was, v.page.clone(), v.turn)
    }) else {
        return;
    };
    if let Some(at) = at {
        page.move_in(app, task);
        page.place(at);
        if was.is_none() {
            page.draws(true);
        }
        return talk(app, task);
    }
    if was.is_none() {
        return;
    }
    // Away at once, but it goes on drawing until its last picture is made.
    page.aside();
    // The agent still needs a page that draws. `Rest` puts it away after its last action.
    if view(task, |v| !v.uses.active()) == Some(true) {
        put_away(app, task, turn);
    }
}

/// Nobody looks at it anymore. After a while it's given back, if nothing happened since `turn`.
fn put_away(app: &AppHandle, task: &str, turn: u64) {
    let (a, id) = (app.clone(), task.to_owned());
    save(app, task, move || {
        let page = view(&id, |v| (v.turn == turn).then(|| v.page.clone()));
        let Some(Some(page)) = page else { return };
        page.draws(false);
        let (b, id) = (a.clone(), id.clone());
        later(&a, rest(), move || {
            if view(&id, |v| v.turn == turn) == Some(true) {
                close(&b, &id, "rests");
            }
        });
    });
    // A page that hangs never gives its last picture. It goes as well.
    let (a, id) = (app.clone(), task.to_owned());
    later(app, rest() + Duration::from_secs(10), move || {
        if view(&id, |v| v.turn == turn) == Some(true) {
            close(&a, &id, "rests");
        }
    });
}

/// The last picture, its address and how far it was scrolled, for when the page is given back.
fn save(app: &AppHandle, task: &str, then: impl FnOnce() + 'static) {
    let shows = now(task).filter(|p| p["error"].is_null() && p["url"] != "about:blank");
    let (Some(shows), Some(page)) = (shows, view(task, |v| v.page.clone())) else {
        return then();
    };
    let id = task.to_owned();
    question(app, task, "spot", json!([]), QUICK, move |scroll| {
        page.shoot(0.88, None, move |picture| {
            let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let when = when.map_or(0, |d| d.as_millis() as u64);
            if let Some(picture) = picture.map(address_of) {
                let what = json!({ "url": shows["url"], "file": shows["file"], "title": shows["title"], "scroll": scroll, "at": when, "picture": picture });
                keep_last(&id, &what);
            }
            then();
        });
    });
}

/// `why`: `rests` (given back, and it can come again as it was) or `crashed`.
fn close(app: &AppHandle, task: &str, why: &str) {
    let Some(v) = state(|s| s.views.remove(task)) else {
        return;
    };
    // WebKit takes it very badly when a question is never answered.
    for (_, a) in v.asked {
        a.answer(false, None);
    }
    for d in v.dialogs {
        d.answer(false, None);
    }
    if let Some(shown) = v.talks {
        shown.end();
    }
    for (_, then) in v.answers {
        then(Value::Null);
    }
    if v.page.close() {
        focus_ours(app, task);
    }
    tell(app, task, json!({ "is": why }));
}

/// Its place is in the window of its chat, which can be another one than before.
pub fn home(app: &AppHandle, task: &str) {
    if let Some(page) = view(task, |v| v.page.clone()) {
        page.move_in(app, task);
    }
    show(app, task, None);
}

/// Those that stand in this window.
pub fn out(app: &AppHandle, window: &str) {
    let mut all: Vec<String> = state(|s| s.views.keys().cloned().collect());
    all.retain(|t| crate::chats::label(app, t) == window);
    for task in all {
        show(app, &task, None);
    }
}

type Waits = HashMap<u64, Box<dyn FnOnce()>>;
thread_local! {
    static WAITING: RefCell<(u64, Waits)> = RefCell::default();
}

/// What runs later is made and used on this thread only. The other one just carries its number.
fn later(app: &AppHandle, wait: Duration, then: impl FnOnce() + 'static) {
    let n = WAITING.with_borrow_mut(|w| {
        w.0 += 1;
        w.1.insert(w.0, Box::new(then));
        w.0
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let _ = app.run_on_main_thread(move || {
            let then = WAITING.with_borrow_mut(|w| w.1.remove(&n));
            if let Some(f) = then {
                f();
            }
        });
    });
}

// ---------- asking the page

/// Asks `page.js`. What comes back is the page's word, and it can be anything. Null: it didn't answer in time.
fn question(
    app: &AppHandle,
    task: &str,
    what: &str,
    with: Value,
    wait: Duration,
    then: impl FnOnce(Value) + 'static,
) {
    let n = number();
    let ask = json!({ "id": n, "what": what, "with": with }).to_string();
    view(task, |v| {
        v.answers.insert(n, Box::new(then));
        v.questions.push_back((n, ask));
    });
    next_question(task);
    let id = task.to_owned();
    later(app, wait, move || {
        let late = view(&id, |v| {
            v.questions.retain(|(q, _)| *q != n);
            v.answers.remove(&n)
        });
        if let Some(Some(then)) = late {
            then(Value::Null);
        }
    });
}

fn next_question(task: &str) {
    let next = view(task, |v| {
        if v.questions.is_empty() {
            return None;
        }
        let waits = v.waits.take()?;
        v.questions.pop_front().map(|(_, ask)| (waits, ask))
    });
    if let Some(Some((waits, ask))) = next {
        waits.answer(&ask);
    }
}

/// What `page.js` says. `reply`: how it hears back.
pub fn heard(task: &str, words: &str, reply: Waiting) {
    let mut words: Value = serde_json::from_str(words).unwrap_or_default();
    if words["is"] == "waits" {
        view(task, |v| v.waits = Some(reply));
        return next_question(task);
    }
    reply.answer("");
    let n = words["id"].as_u64().and_then(|n| u32::try_from(n).ok());
    let then = n.and_then(|n| view(task, |v| v.answers.remove(&n)).flatten());
    if let Some(then) = then {
        then(words["said"].take());
    }
}
