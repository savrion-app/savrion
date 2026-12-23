//! The engine: keeps the tasks going, also when no window is open. Started by the window.
//!
//! `--stop` ends an engine that runs, unless a task works. Then it prints why not, and its exit code is 1. Setup uses it.
//! `--held` prints how much was moved away before a command deleted it, and `--held-delete` deletes it. Also for setup.
//! `--read-file` is only for ourselves: it reads one file and ends. See look.rs.
//! `--fake` allows the test agent. `--idle <seconds>` is how long it stays when nothing works and nobody looks.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod accounts;
mod again;
mod allow;
mod aside;
mod auto;
mod awake;
mod back;
mod backup;
mod bin;
mod branch;
mod branches;
mod bring;
#[cfg(test)]
mod busy;
mod by_hand;
mod calm;
mod caps;
mod checks;
mod clashes;
mod commands;
mod connect;
mod dir;
mod engine;
mod errand;
mod files;
mod find;
mod format;
mod frame;
mod gitless;
mod ground;
mod handover;
mod hidden;
mod house;
mod hub;
mod key;
mod known;
mod later;
mod leave;
mod load;
mod look;
mod loose;
mod lost;
mod many;
mod moved;
mod net;
mod outside;
mod own_agents;
mod own_data;
mod page;
mod picture;
mod pipe;
mod place;
mod plan;
mod plugins;
mod pretend;
mod pulls;
mod recover;
mod resets;
mod rules;
mod schedule_clock;
mod search;
mod self_update;
mod setup;
mod spare;
mod spot;
mod stands;
mod stop;
mod subagents;
mod task;
mod terms;
mod text;
mod time;
mod tree;
mod turns;
mod updates;
mod used;
mod waits;

use engine::{Asker, Engine};
use protocol::*;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::{Instant, sleep, timeout};

fn problem(text: &str, detail: Option<String>) -> Problem {
    Problem {
        kind: ProblemKind::Other,
        text: text.into(),
        detail,
    }
}

fn main() {
    // Started by ourselves, for one file. First of all, so that nothing of it can end up in the log.
    if std::env::args().nth(1).as_deref() == Some(look::READ) {
        look::read_one();
    }
    // Started by an agent, as the tool server that passes on to the engine that works. It has a secret, so nothing is logged.
    if std::env::args().nth(1).as_deref() == Some(agents::bridge::ARGUMENT) {
        return agents::bridge::pass_on();
    }
    // Started by the engine on a Mac, to end its agents when it's gone.
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some(agents::leftovers::GUARD) {
        return agents::leftovers::guard();
    }
    // Started by Claude Code in its own terminal, to say which chat is open there.
    if let [_, what, file] = &std::env::args_os().collect::<Vec<_>>()[..]
        && what == agents::TELLS
    {
        return agents::tell(file.as_ref());
    }
    let data = place::data();
    let log = data.join("engine.log");
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let file = File::options().create(true).append(true).open(&log);
        let _ = file.and_then(|mut f| writeln!(f, "{} {info}", time::now()));
        old(info);
    }));
    if let Err(why) = run(&data) {
        let file = File::options()
            .create(true)
            .append(true)
            .open(data.join("engine.log"));
        let _ = file.and_then(|mut f| writeln!(f, "{} {why}", time::now()));
        eprintln!("{why}");
        std::process::exit(1);
    }
}

fn check_format(data: &Path) -> Result<(), String> {
    match format::newer(data, format::FORMAT, env!("CARGO_PKG_VERSION")) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

fn delete_held(data: &Path) -> Result<(), String> {
    check_format(data)?;
    leave::delete(data)
}

#[test]
fn held_delete_checks_format_even_if_only_held_files_remain() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    fs::create_dir(data.join("aside")).unwrap();
    // A cut-off marker is written again from the data (`format::repair`); a marker of another shape isn't.
    fs::write(data.join("format.json"), "{}").unwrap();
    assert!(delete_held(data).is_err());
}

#[test]
fn held_delete_checks_format() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    assert!(delete_held(data).is_ok());
    fs::write(data.join("list.jsonl"), "").unwrap();
    format::keep(data, format::FORMAT + 1, "future").unwrap();
    assert!(delete_held(data).unwrap_err().contains("future"));
    fs::write(data.join("format.json"), "{").unwrap();
    assert!(delete_held(data).is_err());
}

fn run(data: &Path) -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let idle = args
        .iter()
        .position(|a| a == "--idle")
        .and_then(|i| args.get(i + 1)?.parse().ok())
        .unwrap_or(60);
    let fake = args.iter().any(|a| a == "--fake");

    // Started by ourselves, to ask a Git that hangs to end. See `git::end_gently_with`.
    #[cfg(windows)]
    if let [only, pid] = &args[..]
        && only == "--end-git"
    {
        let asked = pid.parse().is_ok_and(git::ask_to_end);
        std::process::exit(i32::from(!asked));
    }

    let text = |e: std::io::Error| e.to_string();
    if args.iter().any(|a| a == "--stop") {
        if let Err(why) = stop::stop(data) {
            println!("{why}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--held") {
        print!("{}", leave::held(data));
        return Ok(());
    }
    if args.iter().any(|a| a == "--held-delete") {
        if let Err(left) = delete_held(data) {
            print!("{left}");
            std::process::exit(1);
        }
        return Ok(());
    }
    check_format(data)?;
    #[cfg(not(unix))]
    fs::create_dir_all(data).map_err(text)?;
    // Windows gives the lock back when this process ends, however it ends.
    // A second Unix launch must not truncate an existing file before it gets the lock.
    let one = File::options()
        .create(true)
        .write(true)
        .truncate(cfg!(windows))
        .open(data.join("engine.lock"))
        .map_err(text)?;
    if one.try_lock().is_err() {
        eprintln!("The engine is already running.");
        return Ok(());
    }
    // Takes a while on a Mac and Linux, so it goes on beside the rest.
    if std::env::var_os("SAVRION_POS").is_none() {
        computer::begin();
    }
    // An agent of an engine that crashed can still write in a project. Only with the lock: then that engine is gone.
    if let Some(said) = agents::leftovers::start(data) {
        note(data, &said);
    }
    // A marker that a power cut damaged, when the data says clearly which format it has. Before the backup copies it.
    if let Some(said) = format::repair(data, format::FORMAT, env!("CARGO_PKG_VERSION"))? {
        note(data, &said);
    }
    // A newer engine may have finished between the first check and the lock.
    // Opening the store can already rewrite the list of tasks.
    check_format(data)?;
    // After the change an older Savrion can't open the data. Without a backup, nothing changes and the engine stops here.
    backup::before_change(data, format::FORMAT, env!("CARGO_PKG_VERSION"))?;
    if let Ok(me) = std::env::current_exe() {
        git::end_gently_with(me, vec!["--end-git".into()]);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .map_err(text)?;
    let ended = runtime.block_on(async {
        let e = Engine::open(data, fake)
            .map_err(|p| format!("{} {}", p.text, p.detail.unwrap_or_default()))?;
        format::keep(data, format::FORMAT, env!("CARGO_PKG_VERSION")).map_err(text)?;
        let secret = format!("{:032x}", time::random());
        let mut door =
            pipe::Listener::open(data, &format!("{:032x}", time::random())).map_err(text)?;
        write_address(data, &format!("{}\n{secret}\n", door.name())).map_err(text)?;
        tokio::spawn(known::run(e.clone()));
        tokio::spawn(gitless::run(e.clone()));
        tokio::spawn(waits::run(e.clone()));
        // First of all: an agent that an update left broken comes back before a task starts it.
        self_update::start(&e);
        e.wake();
        tokio::spawn(auto::run(e.clone()));
        tokio::spawn(auto::ask(e.clone()));
        tokio::spawn(awake::run(e.clone()));
        tokio::spawn(pulls::run(e.clone()));
        tokio::spawn(clashes::run(e.clone()));
        tokio::spawn(Engine::check_chats(Arc::downgrade(&e)));
        tokio::spawn(bring::run(e.clone()));
        tokio::spawn(later::run(e.clone()));

        #[cfg(unix)]
        tokio::spawn(on_signal(data.to_owned()));

        let cleans = e.clone();
        tokio::spawn(async move {
            loop {
                let e = cleans.clone();
                let _ = tokio::task::spawn_blocking(move || e.clean()).await;
                sleep(Duration::from_secs(86_400)).await;
            }
        });

        let looks = e.clone();
        tokio::spawn(async move {
            loop {
                sleep(tree::LOOK).await;
                if looks.trees.any() {
                    let e = looks.clone();
                    let _ = tokio::task::spawn_blocking(move || tree::Trees::look(&e)).await;
                }
            }
        });

        let mut quiet = Instant::now();
        let mut clock = schedule_clock::HoldClock::new(quiet, std::time::SystemTime::now());
        let limit = Duration::from_secs(idle);
        loop {
            tokio::select! {
                came = door.accept() => match came {
                    Ok(stream) => {
                        quiet = Instant::now();
                        tokio::spawn(window(e.clone(), stream, secret.clone()));
                    }
                    Err(_) => sleep(Duration::from_millis(50)).await,
                },
                _ = e.quit.notified() => {
                    // What still writes a file can end, and the reply can get out.
                    let began = Instant::now();
                    let mut waited_for = vec![];
                    while engine::jobs() > 0 {
                        if began.elapsed() > Duration::from_secs(2) && waited_for.is_empty() {
                            waited_for = engine::jobs_where();
                        }
                        sleep(Duration::from_millis(10)).await;
                    }
                    if began.elapsed() > Duration::from_secs(2) {
                        let waited = format!("{} ms, for {}", began.elapsed().as_millis(), waited_for.join(", "));
                        let file = File::options().create(true).append(true).open(data.join("engine.log"));
                        let _ = file.and_then(|mut f| writeln!(f, "{} the end waited {waited} for work to finish", time::now()));
                    }
                    sleep(Duration::from_millis(50)).await;
                    // Unless a task began in the meantime.
                    if e.working().is_none() {
                        e.terms.close_all(&e);
                        e.hold_files();
                        let _ = fs::remove_file(place::address(data));
                        end_programs().await;
                        return Ok(());
                    }
                }
                _ = sleep((limit / 4).max(Duration::from_millis(100))) => {}
            }
            clock.check(Instant::now(), std::time::SystemTime::now(), &e.hold_clock);
            // A terminal goes on when the window closes, with what runs in it. So does a website that an agent started.
            if !e.hub.idle()
                || engine::jobs() > 0
                || e.terms.alive()
                || task::programs::any(&e.serving)
                || e.auto.keeps()
            {
                quiet = Instant::now();
            } else if quiet.elapsed() >= limit {
                e.hold_files();
                let _ = fs::remove_file(place::address(data));
                end_programs().await;
                return Ok(());
            }
        }
    });
    // What has to finish was waited for. Anything still on a thread now only looks, or what it makes counts only once it's
    // whole, as after a kill; waiting for it held up Quit and updates for up to a minute.
    runtime.shutdown_timeout(Duration::from_millis(500));
    ended
}

/// What agents and checks started ends with the engine. Windows does that by itself when the engine's handles close.
async fn end_programs() {
    #[cfg(unix)]
    let _ = tokio::task::spawn_blocking(agents::end_all).await;
    // Nothing is left for the next start to clean up.
    agents::leftovers::finish();
}

/// A line in the log.
fn note(data: &Path, text: &str) {
    let file = File::options()
        .create(true)
        .append(true)
        .open(data.join("engine.log"));
    let _ = file.and_then(|mut f| writeln!(f, "{} {text}", time::now()));
}

/// Asked to stop by the system, such as at log out, or by `kill`: first everything that agents started, which runs in
/// process groups of its own and wouldn't get the signal.
#[cfg(unix)]
async fn on_signal(data: std::path::PathBuf) {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut term), Ok(mut int), Ok(mut hup)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
        signal(SignalKind::hangup()),
    ) else {
        return;
    };
    let code = tokio::select! {
        _ = term.recv() => libc::SIGTERM,
        _ = int.recv() => libc::SIGINT,
        _ = hup.recv() => libc::SIGHUP,
    };
    end_programs().await;
    let _ = fs::remove_file(place::address(&data));
    std::process::exit(128 + code);
}

/// In one go, so a window never reads half of it.
fn write_address(data: &Path, text: &str) -> std::io::Result<()> {
    computer::save(&place::address(data), text.as_bytes())
}

/// One window, until it goes away.
async fn window(
    e: Arc<Engine>,
    stream: impl AsyncRead + AsyncWrite + Send + 'static,
    secret: String,
) {
    let (mut from, to) = tokio::io::split(stream);
    let Ok(Ok(first)) = timeout(Duration::from_secs(5), frame::read(&mut from)).await else {
        return;
    };
    let Ok(Request {
        id,
        call: Call::Hello { v, secret: theirs },
    }) = serde_json::from_slice(&first)
    else {
        return;
    };
    if theirs != secret {
        return;
    }
    let window = Arc::new(hub::Window::default());
    let hello = Asker {
        window: window.clone(),
        id,
        replied: false,
    };
    if v != VERSION {
        let text = "The window and the engine of Savrion have different versions. Close Savrion and start it again.";
        hello.reply(Err(problem(text, None)));
        window.close();
        return window.write(to).await;
    }
    hello.reply(Ok(Reply::Done));
    e.hub.add_window(&window);
    // What is open in the folders, and how far copies are behind, can have changed while no window looked.
    e.clashes.poke();
    let writer = window.clone();
    let mut writing = tokio::spawn(async move { writer.write(to).await });
    loop {
        let json = tokio::select! {
            read = frame::read(&mut from) => match read { Ok(json) => json, Err(_) => break },
            _ = &mut writing => break,
        };
        let request: serde_json::Result<Request> = serde_json::from_slice(&json);
        match request {
            Ok(r) => e.call(
                r.call,
                Asker {
                    window: window.clone(),
                    id: r.id,
                    replied: false,
                },
            ),
            Err(why) => {
                // It still gets its reply, if we can tell which one it waits for.
                let json: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
                let Some(id) = json["id"].as_u64() else { break };
                let wrong = problem(
                    "The engine doesn't know this request.",
                    Some(why.to_string()),
                );
                Asker {
                    window: window.clone(),
                    id,
                    replied: false,
                }
                .reply(Err(wrong));
            }
        }
    }
    e.window_gone(&window);
    writing.abort();
}
