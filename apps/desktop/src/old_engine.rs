//! An engine of an older Savrion that still works when a newer window opens. The engine goes on without a window, so it can be
//! there after an update, or after the user put the new version in its place by hand. It would answer this window too, but it
//! doesn't know what is new.
//!
//! It is asked to end, never made to: what it says counts. While something works in it, this window uses it and asks again later.

use crate::frame;
use crate::link::{open, reply_id};
use crate::quitting::QUITTING;
use crate::update::release;
use protocol::{Call, Outcome, Push, Reply, Request};
use std::fs::{File, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::{sleep, timeout};

const MINE: &str = env!("CARGO_PKG_VERSION");
/// How long it is used before it is asked again.
const AGAIN: Duration = Duration::from_secs(60);

/// An engine writes its version in `format.json` before it lets a window in, and only one can have the data at a time. So while
/// one answers, this is its version. Not known, the same or newer: false.
fn older(data: &Path, mine: &str) -> bool {
    let by = computer::load::<serde_json::Value>(&data.join("format.json"))
        .and_then(|kept| release::version(kept["by"].as_str()?));
    matches!((by, release::version(mine)), (Some(by), Some(mine)) if by < mine)
}

/// An engine holds this lock as long as it lives.
pub fn lives(data: &Path) -> bool {
    File::open(data.join("engine.lock"))
        .is_ok_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)))
}

/// True: there was an older one, and it is gone. False: whoever answers is the one to work with.
pub async fn made_room(data: &Path) -> bool {
    made_room_for(data, MINE).await
}

async fn made_room_for(data: &Path, mine: &str) -> bool {
    if !older(data, mine)
        || !timeout(Duration::from_secs(5), agrees(data))
            .await
            .unwrap_or(false)
    {
        return false;
    }
    let began = Instant::now();
    while lives(data) {
        // Something began just after it agreed, and then it goes on.
        let late = began.elapsed() > Duration::from_secs(2);
        if late && matches!(open(data).await, Ok(Ok(_))) || began.elapsed() > AGAIN {
            return false;
        }
        sleep(Duration::from_millis(20)).await;
    }
    true
}

/// On a connection of its own, so the one of the page stays as it is.
async fn agrees(data: &Path) -> bool {
    let Ok(Ok(mut pipe)) = open(data).await else {
        return false;
    };
    // An automation that starts in a few minutes has to find an engine at that moment.
    match ask(&mut pipe, 1, Call::EngineCalm {}).await {
        Some(Outcome::Ok(Reply::Calm { calm }))
            if calm.works.is_empty() && calm.runs.is_empty() && !calm.soon => {}
        _ => return false,
    }
    matches!(
        ask(&mut pipe, 2, Call::EngineStopForUpdate {}).await,
        Some(Outcome::Ok(Reply::Done))
    )
}

async fn ask(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
    id: u64,
    call: Call,
) -> Option<Outcome> {
    let json = serde_json::to_vec(&Request { id, call }).ok()?;
    frame::write(pipe, &json).await.ok()?;
    loop {
        // The first list and what happens come in between.
        let json = String::from_utf8(frame::read(pipe).await.ok()?).ok()?;
        if reply_id(&json) == Some(id) {
            return match serde_json::from_str(&json).ok()? {
                Push::Reply { result, .. } => Some(result),
                _ => None,
            };
        }
    }
}

/// As long as this window talks with an engine. When an older one is done with its work it ends, and the window starts its own.
/// Never comes back.
pub async fn later(data: &Path) {
    later_for(data, MINE, AGAIN).await;
}

async fn later_for(data: &Path, mine: &str, every: Duration) {
    while older(data, mine) {
        sleep(every).await;
        // Quit and an update ask it themselves.
        if !QUITTING.taken() {
            made_room_for(data, mine).await;
        }
    }
    std::future::pending().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place;
    use protocol::{Calm, Problem, ProblemKind};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    /// An engine as a window sees it: its lock, its address and what it answers.
    struct Pretend {
        data: tempfile::TempDir,
        s: Arc<State>,
    }

    #[derive(Default)]
    struct State {
        lock: Mutex<Option<File>>,
        works: AtomicBool,
        soon: AtomicBool,
        /// Something begins between the question what works and the one to end.
        begins: AtomicBool,
        /// It agrees, but something began and it goes on.
        stays: AtomicBool,
        came: AtomicUsize,
        asked_to_end: AtomicUsize,
        over: tokio::sync::Notify,
    }

    impl Pretend {
        fn new(by: Option<&str>) -> Self {
            let data = tempfile::tempdir().unwrap();
            let at = data.path().to_owned();
            if let Some(by) = by {
                std::fs::write(at.join("format.json"), by).unwrap();
            }
            let lock = File::create(at.join("engine.lock")).unwrap();
            lock.try_lock().unwrap();
            let s = Arc::new(State {
                lock: Mutex::new(Some(lock)),
                ..State::default()
            });
            let state = s.clone();
            #[cfg(windows)]
            {
                use tokio::net::windows::named_pipe::ServerOptions;
                let id = at.file_name().unwrap().to_string_lossy().into_owned();
                let name = format!(r"\\.\pipe\savrion-test-{}-{id}", std::process::id());
                std::fs::write(place::address(&at), format!("{name}\nsecret\n")).unwrap();
                let mut next = ServerOptions::new().create(&name).unwrap();
                tokio::spawn(async move {
                    loop {
                        tokio::select! {
                            _ = next.connect() => {}
                            _ = state.over.notified() => return,
                        }
                        let new = ServerOptions::new().create(&name).unwrap();
                        let came = std::mem::replace(&mut next, new);
                        tokio::spawn(state.clone().answers(at.clone(), came));
                    }
                });
            }
            #[cfg(unix)]
            {
                let name = at.join("engine.sock");
                let door = tokio::net::UnixListener::bind(&name).unwrap();
                std::fs::write(place::address(&at), format!("{}\nsecret\n", name.display()))
                    .unwrap();
                tokio::spawn(async move {
                    loop {
                        tokio::select! {
                            came = door.accept() => {
                                tokio::spawn(state.clone().answers(at.clone(), came.unwrap().0));
                            }
                            _ = state.over.notified() => return,
                        }
                    }
                });
            }
            Self { data, s }
        }

        fn by(version: &str) -> Self {
            Self::new(Some(&format!(r#"{{"format":2,"by":"{version}"}}"#)))
        }

        fn at(&self) -> &Path {
            self.data.path()
        }

        fn asked(&self) -> (usize, usize) {
            let n = |a: &AtomicUsize| a.load(Ordering::SeqCst);
            (n(&self.s.came), n(&self.s.asked_to_end))
        }
    }

    impl State {
        async fn answers(
            self: Arc<Self>,
            data: std::path::PathBuf,
            mut pipe: impl AsyncRead + AsyncWrite + Unpin,
        ) {
            let on = |a: &AtomicBool| a.load(Ordering::SeqCst);
            self.came.fetch_add(1, Ordering::SeqCst);
            loop {
                let json = tokio::select! {
                    // Its end closes every connection.
                    _ = async { while self.lock.lock().unwrap().is_some() { sleep(Duration::from_millis(5)).await } } => return,
                    json = frame::read(&mut pipe) => json,
                };
                let Ok(json) = json else { return };
                let Request { id, call } = serde_json::from_slice(&json).unwrap();
                let title = || vec!["Fix the total".to_owned()];
                let result = match call {
                    Call::Hello { .. } => Outcome::Ok(Reply::Done),
                    Call::EngineCalm {} => Outcome::Ok(Reply::Calm {
                        calm: Calm {
                            works: if on(&self.works) { title() } else { vec![] },
                            soon: on(&self.soon),
                            ..Calm::default()
                        },
                    }),
                    Call::EngineStopForUpdate {} => {
                        self.asked_to_end.fetch_add(1, Ordering::SeqCst);
                        if on(&self.works) || on(&self.begins) {
                            Outcome::Err(Problem {
                                kind: ProblemKind::Other,
                                text: "“Fix the total” is still working.".into(),
                                detail: None,
                            })
                        } else {
                            Outcome::Ok(Reply::Done)
                        }
                    }
                    other => panic!("an old engine doesn't expect {other:?}"),
                };
                let ends = matches!(call, Call::EngineStopForUpdate {})
                    && matches!(result, Outcome::Ok(_))
                    && !on(&self.stays);
                // What happens comes in between.
                for push in [
                    Push::Changes { changes: vec![] },
                    Push::Reply { id, result },
                ] {
                    let json = serde_json::to_vec(&push).unwrap();
                    if frame::write(&mut pipe, &json).await.is_err() {
                        return;
                    }
                }
                if ends {
                    sleep(Duration::from_millis(60)).await;
                    let _ = std::fs::remove_file(place::address(&data));
                    self.over.notify_one();
                    *self.lock.lock().unwrap() = None;
                }
            }
        }
    }

    #[tokio::test]
    async fn an_older_engine_with_nothing_to_do_makes_room() {
        let old = Pretend::by("0.1.2");
        let mut page = open(old.at()).await.unwrap().unwrap();
        assert!(lives(old.at()));
        assert!(made_room_for(old.at(), "0.1.3").await);
        assert!(!lives(old.at()), "a new one can start at once");
        assert!(!place::address(old.at()).exists());
        let hears = async { while frame::read(&mut page).await.is_ok() {} };
        assert!(
            timeout(Duration::from_secs(5), hears).await.is_ok(),
            "the window hears it"
        );
        assert_eq!(old.asked(), (2, 1));
    }

    #[tokio::test]
    async fn one_that_works_is_used_and_ends_when_it_is_done() {
        let old = Pretend::by("0.1.2");
        old.s.works.store(true, Ordering::SeqCst);
        let mut page = open(old.at()).await.unwrap().unwrap();
        assert!(!made_room_for(old.at(), "0.1.3").await);
        assert_eq!(old.asked().1, 0, "it isn't even asked");
        let hello = ask(&mut page, 7, Call::EngineCalm {}).await;
        assert!(hello.is_some(), "the connection of the page still works");

        let every = Duration::from_millis(30);
        let waits = later_for(old.at(), "0.1.3", every);
        assert!(timeout(every * 6, waits).await.is_err());
        assert!(lives(old.at()), "however often it was asked");
        old.s.works.store(false, Ordering::SeqCst);
        tokio::select! {
            () = later_for(old.at(), "0.1.3", every) => unreachable!("it never comes back"),
            gone = timeout(Duration::from_secs(5), async { while frame::read(&mut page).await.is_ok() {} }) => gone.unwrap(),
        }
        assert!(!lives(old.at()));
        assert_eq!(old.asked().1, 1);
    }

    #[tokio::test]
    async fn its_no_counts_also_when_it_seemed_calm() {
        let old = Pretend::by("0.1.2");
        old.s.begins.store(true, Ordering::SeqCst);
        assert!(!made_room_for(old.at(), "0.1.3").await);
        assert_eq!(old.asked().1, 1);
        assert!(lives(old.at()));
        assert!(matches!(open(old.at()).await, Ok(Ok(_))));
    }

    #[tokio::test]
    async fn one_that_said_yes_but_goes_on_is_used() {
        let old = Pretend::by("0.1.2");
        old.s.stays.store(true, Ordering::SeqCst);
        let began = Instant::now();
        assert!(!made_room_for(old.at(), "0.1.3").await);
        assert!(began.elapsed() < Duration::from_secs(10));
        assert!(lives(old.at()));
    }

    #[tokio::test]
    async fn an_automation_that_starts_soon_finds_the_engine_there() {
        let old = Pretend::by("0.1.2");
        old.s.soon.store(true, Ordering::SeqCst);
        assert!(!made_room_for(old.at(), "0.1.3").await);
        assert_eq!(old.asked().1, 0);
    }

    #[tokio::test]
    async fn the_same_a_newer_and_an_unknown_one_are_left_alone() {
        for by in [
            Some(r#"{"format":2,"by":"0.1.3"}"#),
            Some(r#"{"format":2,"by":"0.1.4"}"#),
            Some(r#"{"format":2,"by":"0.1.10"}"#),
            Some(r#"{"format":2,"by":"1.0.0"}"#),
            Some(r#"{"format":2}"#),
            Some(r#"{"format":2,"by":"future"}"#),
            Some(r#"{"format":2,"by":3}"#),
            Some("{"),
            None,
        ] {
            let one = Pretend::new(by);
            assert!(!made_room_for(one.at(), "0.1.3").await, "{by:?}");
            let never = later_for(one.at(), "0.1.3", Duration::from_millis(1));
            assert!(timeout(Duration::from_millis(40), never).await.is_err());
            assert_eq!(one.asked(), (0, 0), "{by:?}");
            assert!(lives(one.at()));
        }
    }

    #[tokio::test]
    async fn without_an_engine_there_is_nothing_to_ask() {
        let data = tempfile::tempdir().unwrap();
        assert!(!lives(data.path()));
        std::fs::write(
            data.path().join("format.json"),
            r#"{"format":2,"by":"0.1.2"}"#,
        )
        .unwrap();
        assert!(!made_room_for(data.path(), "0.1.3").await);
    }

    #[test]
    fn the_version_of_this_window_can_be_compared() {
        assert!(release::version(MINE).is_some());
    }
}
