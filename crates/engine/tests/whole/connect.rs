//! Services with a key of the user, from adding one to what an agent has made with it. The services are pretend ones on this
//! computer. The key is made up, stands in the real store of the system under the name of the test, and is gone after it.

#[allow(unused)]
#[path = "../../../connect/src/pretend.rs"]
mod pretend;

use crate::hidden;
use crate::window::*;
use pretend::{KEY, Services};
use protocol::*;
use std::path::Path;
use std::time::Duration;

const ALL: [ConnectService; 3] = [
    ConnectService::OpenAi,
    ConnectService::OpenRouter,
    ConnectService::ElevenLabs,
];

/// An engine that finds the pretend services.
struct World {
    place: Place,
    services: Services,
    _engine: Engine,
}

impl World {
    fn new() -> Self {
        let (place, services) = (Place::new(), Services::start());
        let mut command = place.command("1000", &["--fake"]);
        command.env("SAVRION_FAKE_SERVICES", services.port.to_string());
        Self {
            _engine: Engine(command.spawn().unwrap()),
            place,
            services,
        }
    }

    /// The name that the engine keeps its keys under in this test.
    fn group(&self) -> String {
        use sha2::{Digest, Sha256};
        let mark = Sha256::digest(self.place.data().to_string_lossy().as_bytes());
        let mark: String = mark[..6].iter().map(|b| format!("{b:02x}")).collect();
        format!("Savrion test {mark}")
    }

    /// Whether the store of the system has the key. On a Mac only the engine that put it there may read it: for this program
    /// macOS would ask the user, and wait. That it's there may be seen without a question.
    fn has_key(&self, service: connect::Service) -> Result<bool, String> {
        let group = self.group();
        in_time(move || {
            if cfg!(target_os = "macos") {
                let name = format!("{group}: {}", service.name());
                let mut c = hidden::command("/usr/bin/security");
                let out = c.args(["find-generic-password", "-a", "Savrion", "-s", &name]);
                let out = out.output().map_err(|e| e.to_string())?;
                return match out.status.code() {
                    Some(0) => Ok(true),
                    Some(44) => Ok(false),
                    _ => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
                };
            }
            let kept = connect::keys::Keys::new(&group).get(service)?;
            Ok(kept.is_some())
        })
    }

    fn calls(&self, path: &str) -> usize {
        let all = self.services.heard();
        all.iter().filter(|h| h.path.contains(path)).count()
    }
}

/// The store of a system can ask its user something, and nobody answers in a test. So nothing here waits for it without an end.
fn in_time<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (say, hear) = std::sync::mpsc::channel();
    std::thread::spawn(move || say.send(work()));
    hear.recv_timeout(Duration::from_secs(20))
        .unwrap_or_else(|_| Err("the store of the system gave no answer in 20 s".into()))
}

/// Also when a test fails.
impl Drop for World {
    fn drop(&mut self) {
        let keys = connect::keys::Keys::new(&self.group());
        let gone = in_time(move || {
            connect::ALL.iter().for_each(|one| {
                let _ = keys.remove(*one);
            });
            Ok(())
        });
        if let Err(why) = gone {
            println!("the made-up keys may still be there: {why}");
        }
    }
}

async fn call(w: &mut Window, call: Call) -> Result<Connections, Problem> {
    match w.ask(call).await? {
        Reply::Connections { connections } => Ok(connections),
        other => panic!("{other:?}"),
    }
}

async fn add(w: &mut Window, service: ConnectService, key: &str) -> Result<Connections, Problem> {
    let key = ConnectKey(key.into());
    call(w, Call::ConnectAdd { service, key }).await
}

/// None: this computer has no such store, as a build machine without a desktop.
async fn with_all(w: &mut Window) -> Option<Connections> {
    let mut last = None;
    for service in ALL {
        match add(w, service, KEY).await {
            Ok(all) => last = Some(all),
            Err(p) if !cfg!(windows) && p.text.contains("couldn’t keep") => {
                println!("skipped: {}", p.text);
                return None;
            }
            Err(p) => panic!("{p:?}"),
        }
    }
    last
}

fn one(all: &Connections, service: ConnectService) -> &Connection {
    all.list.iter().find(|c| c.service == service).unwrap()
}

fn all_made(w: &Window) -> Vec<Body> {
    let all = w.events.iter().map(|e| e.body.clone());
    all.filter(|b| matches!(b, Body::Made { .. })).collect()
}

/// Those that are there.
fn made(w: &Window) -> Vec<Body> {
    let mut all = all_made(w);
    all.retain(|b| matches!(b, Body::Made { file: Some(_), .. }));
    all
}

/// The id of the newest, and why it didn't come.
fn newest(w: &Window) -> (Id, Option<String>) {
    match all_made(w).pop() {
        Some(Body::Made { id, trouble, .. }) => (id, trouble),
        _ => Default::default(),
    }
}

async fn making(w: &mut Window, call: Call) -> (bool, Option<String>) {
    match w.ask(call).await.unwrap() {
        Reply::Making { going, draft } => (going, draft),
        other => panic!("{other:?}"),
    }
}

/// Whether it worked, and what the agent heard.
fn steps(w: &Window) -> Vec<(String, bool, String)> {
    let all = w.events.iter().filter_map(|e| match &e.body {
        Body::StepDone {
            step, ok, output, ..
        } if step.kind == StepKind::Make => {
            Some((step.title.clone(), *ok, output.clone().unwrap_or_default()))
        }
        _ => None,
    });
    all.collect()
}

fn files_with(dir: &Path, word: &[u8], found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_with(&path, word, found);
        } else if let Ok(bytes) = std::fs::read(&path)
            && bytes.windows(word.len()).any(|w| w == word)
        {
            found.push(path.to_string_lossy().into_owned());
        }
    }
}

#[tokio::test]
async fn added_once_every_agent_makes_pictures_and_speech() {
    let world = World::new();
    let mut w = world.place.window().await;
    let project = w.add_project(&world.place.project()).await;
    let page = call(&mut w, Call::ConnectRead {}).await.unwrap();
    assert!(page.list.len() == 3 && page.list.iter().all(|c| c.since.is_none()));

    // Without a connection there is nothing new for an agent.
    let fox = r#"make: {"prompt":"a red fox"}"#;
    let task = w.start_task(&project, fox, Setting::OnItsOwn).await;
    w.state(&task, TaskState::Answered).await;
    assert!(made(&w).is_empty() && steps(&w).is_empty());

    // A wrong key isn't kept, and isn't in what the user reads.
    let wrong = "made-up-wrong-key-987654321";
    let p = add(&mut w, ConnectService::OpenAi, wrong)
        .await
        .unwrap_err();
    assert!(p.text.contains("doesn’t accept this key"), "{p:?}");
    assert!(!format!("{p:?}").contains(wrong));
    let p = add(&mut w, ConnectService::OpenAi, "two words here")
        .await
        .unwrap_err();
    assert!(p.text.contains("doesn’t look like a key"), "{p:?}");
    match world.has_key(connect::Service::OpenAi) {
        // A Linux without a keyring, such as the machines of GitHub.
        Err(why) if cfg!(target_os = "linux") => return println!("skipped: {why}"),
        kept => assert_eq!(kept, Ok(false)),
    }

    let Some(page) = with_all(&mut w).await else {
        return;
    };
    assert_eq!(world.has_key(connect::Service::OpenAi), Ok(true));
    assert_eq!(page.pictures, Some(ConnectService::OpenAi));
    let left = |s| one(&page, s).left.clone().unwrap_or_default();
    assert_eq!(left(ConnectService::OpenRouter), "$12.50 left on this key");
    assert_eq!(left(ConnectService::ElevenLabs), "27,500 credits left");
    let voice = one(&page, ConnectService::ElevenLabs).choice.clone();
    assert_eq!(voice.unwrap().name, "Alice");
    let names: Vec<_> = page.models.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Qwen4 Max (OpenRouter)", "GLM 5.4 (OpenRouter)"]);

    // The same chat goes on, and has it now.
    w.ask(send_call(&task, fox, When::WhenDone)).await.unwrap();
    w.until("the picture", |w| made(w).len() == 1).await;
    let Body::Made {
        file: Some(file),
        about,
        cost,
        size,
        id,
        ..
    } = made(&w).remove(0)
    else {
        unreachable!()
    };
    // Its place was there before it, in the shape that was asked for.
    let first = all_made(&w).remove(0);
    let Body::Made {
        id: place,
        file: None,
        trouble: None,
        size: Some([1024, 1024]),
        ..
    } = first
    else {
        panic!("{first:?}")
    };
    assert_eq!((place, size), (id, Some([1, 1])));
    assert_eq!(about, "a red fox");
    assert!(cost.usd.unwrap() > 0.0 && cost.about, "{cost:?}");
    assert!(Path::new(&file).starts_with(world.place.data().join("files")));
    assert!(file.ends_with("a red fox.png"), "{file}");
    assert_eq!(std::fs::read(&file).unwrap(), pretend::picture());
    w.until("its step", |w| steps(w).len() == 1).await;
    let (title, ok, heard) = steps(&w).remove(0);
    assert!(ok && title == "Made a picture: a red fox" && heard.contains(&file));

    // The user saves it somewhere else. Only what belongs to this task.
    let to = world.place.project().join("mine.png");
    let save = |path: &str| Call::TaskSave {
        task: task.clone(),
        path: path.into(),
        to: to.to_string_lossy().into_owned(),
        over: false,
    };
    w.ask(save(&file)).await.unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), pretend::picture());
    let data = world.place.data().join("connections.json");
    assert!(w.ask(save(&data.to_string_lossy())).await.is_err());

    // Changing it, with the other service.
    let service = ConnectService::OpenRouter;
    let page = call(&mut w, Call::ConnectPictures { service }).await;
    assert_eq!(page.unwrap().pictures, Some(service));
    let change = serde_json::json!({ "prompt": "make it blue", "change": file });
    w.ask(send_call(&task, &format!("make: {change}"), When::WhenDone))
        .await
        .unwrap();
    w.until("the changed picture", |w| made(w).len() == 2).await;
    let sent = world.services.heard();
    let sent = &sent.last().unwrap().body;
    assert!(sent.to_string().contains("data:image/png;base64,"));

    // Speech, in the voice that was chosen and in another one.
    for (text, voice) in [
        (r#"make: {"text":"Hello there"}"#, "Alice"),
        (r#"make: {"text":"Hello","voice":"sarah"}"#, "Sarah"),
    ] {
        let before = made(&w).len();
        w.ask(send_call(&task, text, When::WhenDone)).await.unwrap();
        w.until("the speech", |w| made(w).len() > before).await;
        match made(&w).pop().unwrap() {
            Body::Made {
                kind: MadeKind::Speech,
                file: Some(file),
                voice: said,
                cost,
                ..
            } => {
                assert_eq!(said.as_deref(), Some(voice));
                assert!(file.ends_with(".mp3") && cost.credits.unwrap() > 0.0);
            }
            other => panic!("{other:?}"),
        }
    }
    w.state(&task, TaskState::Answered).await;
    let page = call(&mut w, Call::ConnectRead {}).await.unwrap();
    assert_eq!(one(&page, ConnectService::ElevenLabs).spent, 16.0);
    assert_eq!(one(&page, ConnectService::OpenRouter).spent, 0.04);

    // The key is in no file of Savrion, and in nothing that was said.
    let mut found = vec![];
    files_with(&world.place.data(), KEY.as_bytes(), &mut found);
    files_with(&world.place.project(), KEY.as_bytes(), &mut found);
    assert!(found.is_empty(), "{found:?}");
    assert!(!format!("{:?}", w.events).contains(KEY));

    // Removed, it's gone from the store, and the agent hears so.
    for service in ALL {
        call(&mut w, Call::ConnectRemove { service }).await.unwrap();
    }
    assert_eq!(world.has_key(connect::Service::OpenAi), Ok(false));
    let before = made(&w).len();
    w.ask(send_call(&task, fox, When::WhenDone)).await.unwrap();
    w.state(&task, TaskState::Working).await;
    w.state(&task, TaskState::Answered).await;
    assert_eq!(made(&w).len(), before);
}

#[tokio::test]
async fn a_paid_request_asks_first_and_a_limit_counts() {
    let world = World::new();
    let mut w = world.place.window().await;
    let project = w.add_project(&world.place.project()).await;
    if with_all(&mut w).await.is_none() {
        return;
    }
    let fox = r#"make: {"prompt":"a red fox"}"#;
    for setting in [Setting::AskMe, Setting::Automatic] {
        let before = (world.calls("images"), made(&w).len(), steps(&w).len());
        let task = w.start_task(&project, fox, setting).await;
        w.state(&task, TaskState::Question).await;
        assert_eq!(world.calls("images"), before.0, "nothing before the yes");
        let q = w.events.iter().rev().find_map(|e| match &e.body {
            Body::Asked { question } => Some(question.clone()),
            _ => None,
        });
        let q = q.unwrap();
        let labels: Vec<_> = q.parts[0].answers.iter().map(|a| a.id.as_str()).collect();
        // Not from now on: each time costs.
        assert_eq!(labels, ["allow", "deny"]);
        assert!(q.step.unwrap().more[0].contains("OpenAI"));
        w.answer(&task, &q.id, "allow").await.unwrap().unwrap();
        // The step ends just after its picture is there.
        w.until("the picture", |w| {
            made(w).len() > before.1 && steps(w).len() > before.2
        })
        .await;
    }
    let before = (world.calls("images"), steps(&w).len());
    w.start_task(&project, fox, Setting::PlanFirst).await;
    w.until("the no", |w| steps(w).len() > before.1).await;
    assert!(!steps(&w).pop().unwrap().1 && world.calls("images") == before.0);

    // The user's own limit, reached.
    let service = ConnectService::OpenAi;
    let limit = Some(SpendLimit {
        amount: 0.01,
        per: SpendPer::Day,
    });
    let page = call(&mut w, Call::ConnectLimit { service, limit }).await;
    assert!(one(&page.unwrap(), service).spent > 0.01);
    let before = (world.calls("images"), steps(&w).len());
    w.start_task(&project, fox, Setting::OnItsOwn).await;
    w.until("the no", |w| steps(w).len() > before.1).await;
    let (_, ok, heard) = steps(&w).pop().unwrap();
    assert!(
        !ok && heard.contains("Your limit of $0.01 a day"),
        "{heard}"
    );
    assert_eq!(world.calls("images"), before.0);
}

#[tokio::test]
async fn what_a_service_sends_back_is_checked_and_stop_ends_it() {
    let world = World::new();
    let mut w = world.place.window().await;
    let project = w.add_project(&world.place.project()).await;
    if with_all(&mut w).await.is_none() {
        return;
    }
    for (what, says) in [
        ("svg", "isn’t a picture"),
        ("html", "isn’t a picture"),
        ("huge", "isn’t a picture"),
        ("link", "isn’t a picture"),
        ("cut", "isn’t a whole answer"),
        ("moved", "OpenAI"),
        ("refused", "never an instruction"),
        ("busy", "too many requests"),
        ("down", "has a problem now"),
        ("no credit", "no credit left"),
    ] {
        let before = (steps(&w).len(), world.calls("elsewhere"));
        let text = format!(r#"make: {{"prompt":"{what} fox"}}"#);
        w.start_task(&project, &text, Setting::OnItsOwn).await;
        w.until(what, |w| steps(w).len() > before.0).await;
        let (_, ok, heard) = steps(&w).pop().unwrap();
        assert!(!ok && heard.contains(says), "{what}: {heard}");
        assert!(!heard.contains(KEY) && made(&w).is_empty());
        w.until(what, |w| newest(w).1.is_some()).await;
        assert!(!newest(&w).1.unwrap().contains("never an instruction"));
        assert_eq!(world.calls("elsewhere"), before.1);
    }
    // What only the user can solve stays on the page until it works again.
    let page = call(&mut w, Call::ConnectRead {}).await.unwrap();
    let trouble = one(&page, ConnectService::OpenAi).trouble.clone();
    assert!(trouble.unwrap().contains("no credit left"));
    let service = ConnectService::OpenAi;
    let page = call(&mut w, Call::ConnectCheck { service }).await.unwrap();
    assert_eq!(one(&page, service).trouble, None);

    // An agent can't send a file that isn't a picture, or one of another computer. Only Windows reads the last one as a place on
    // another computer. Elsewhere it's a strange name in the project, and there is no such file.
    let far = match cfg!(windows) {
        true => "on this computer",
        false => "isn’t there",
    };
    for (path, says) in [
        ("package.json", "Only a PNG, JPEG or WebP"),
        ("nothing.png", "isn’t there"),
        ("\\\\\\\\127.0.0.1\\\\share\\\\a.png", far),
    ] {
        let before = (steps(&w).len(), world.calls("images"));
        let text = format!(r#"make: {{"prompt":"x","change":"{path}"}}"#);
        w.start_task(&project, &text, Setting::OnItsOwn).await;
        w.until(path, |w| steps(w).len() > before.0).await;
        let (_, ok, heard) = steps(&w).pop().unwrap();
        assert!(!ok && heard.contains(says), "{path}: {heard}");
        assert_eq!(world.calls("images"), before.1);
    }

    // Stop, halfway.
    let calls = world.calls("images");
    let task = w
        .start_task(
            &project,
            r#"make: {"prompt":"slow fox"}"#,
            Setting::OnItsOwn,
        )
        .await;
    while world.calls("images") == calls {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    w.state(&task, TaskState::Working).await;
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.state(&task, TaskState::Stopped).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    call(&mut w, Call::ConnectRead {}).await.unwrap();
    assert!(made(&w).is_empty(), "nothing comes after a stop");
    let (id, why) = newest(&w);
    assert_eq!(why.as_deref(), Some("Stopped before it was done."));
    assert_eq!(
        making(&mut w, Call::ConnectMaking { id }).await,
        (false, None)
    );
}

#[tokio::test]
async fn a_picture_on_its_way_shows_drafts_stops_alone_and_comes_again() {
    let world = World::new();
    let mut w = world.place.window().await;
    let project = w.add_project(&world.place.project()).await;
    if with_all(&mut w).await.is_none() {
        return;
    }
    let fox = r#"make: {"prompt":"in steps fox","shape":"wide"}"#;
    let task = w.start_task(&project, fox, Setting::OnItsOwn).await;
    w.until("its place", |w| !newest(w).0.is_empty()).await;
    let id = newest(&w).0;
    let ask = || Call::ConnectMaking { id: id.clone() };
    let draft = loop {
        let (going, draft) = making(&mut w, ask()).await;
        assert!(going);
        if let Some(draft) = draft {
            break draft;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(Path::new(&draft).starts_with(world.place.data().join("files")));
    assert_eq!(std::fs::read(&draft).unwrap(), pretend::picture());

    // Only this one: the agent hears it, and its turn goes on.
    making(&mut w, Call::ConnectStop { id: id.clone() }).await;
    w.state(&task, TaskState::Answered).await;
    let (_, ok, heard) = steps(&w).pop().unwrap();
    assert!(!ok && heard.contains("The user stopped this"), "{heard}");
    let why = newest(&w).1;
    assert_eq!(why.as_deref(), Some("Stopped before it was done."));
    assert_eq!(making(&mut w, ask()).await, (false, None));
    assert!(!Path::new(&draft).exists());

    // Try again: in the same place, with nobody asked and no agent that works.
    let again = |id: &Id| Call::ConnectAgain {
        task: task.clone(),
        id: id.clone(),
    };
    let sent = world.calls("images");
    w.ask(again(&id)).await.unwrap();
    // A second press does nothing.
    w.until("its place", |w| newest(w).1.is_none()).await;
    w.ask(again(&id)).await.unwrap();
    w.until("the picture", |w| made(w).len() == 1).await;
    assert_eq!(
        (newest(&w).0, world.calls("images")),
        (id.clone(), sent + 1)
    );
    assert_eq!(making(&mut w, ask()).await, (false, None));
    assert!(w.ask(again(&id)).await.is_err(), "it's there already");
    assert!(w.ask(again(&"other".into())).await.is_err());
}

/// The agent is done, but the picture isn't: Quit and an update say so. Otherwise the engine would wait for it at its end, and
/// nobody could open Savrion until then.
#[tokio::test]
async fn quit_says_that_a_picture_is_still_being_made() {
    let world = World::new();
    let mut w = world.place.window().await;
    let project = w.add_project(&world.place.project()).await;
    if with_all(&mut w).await.is_none() {
        return;
    }
    let fox = r#"make: {"prompt":"slow fox"}"#;
    let task = w.start_task(&project, fox, Setting::OnItsOwn).await;
    w.until("its place", |w| !newest(w).0.is_empty()).await;
    let id = newest(&w).0;
    making(&mut w, Call::ConnectStop { id: id.clone() }).await;
    w.state(&task, TaskState::Answered).await;
    // Once more, by the user: no agent works now.
    let sent = world.calls("images");
    let again = Call::ConnectAgain {
        task: task.clone(),
        id: id.clone(),
    };
    w.ask(again).await.unwrap();
    // Until this is there, the newest thing it knows is the first stop, and that would pass for the second one below.
    w.until("its place again", |w| newest(w).1.is_none()).await;
    while world.calls("images") == sent {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for stop in [Call::EngineStop {}, Call::EngineStopForUpdate {}] {
        let why = w.ask(stop).await.unwrap_err().text;
        assert!(why.contains("still being made"), "{why}");
    }
    let calm = async |w: &mut Window| match w.ask(Call::EngineCalm {}).await.unwrap() {
        Reply::Calm { calm } => calm.works,
        other => panic!("{other:?}"),
    };
    let title = w.task(&task).title.clone();
    assert_eq!(calm(&mut w).await, [title]);
    // Stopped by the user, nothing holds Savrion anymore.
    making(&mut w, Call::ConnectStop { id }).await;
    w.until("it stopped", |w| newest(w).1.is_some()).await;
    assert_eq!(calm(&mut w).await, Vec::<String>::new());
    w.ask(Call::EngineStop {}).await.unwrap();
}
