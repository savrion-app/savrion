//! Before a command can change any file of the user, every file has a copy. What waits for that, what doesn't, and what the
//! agent hears when it can't be.

use crate::folder::{read, say, start_in};
use crate::window::*;
use protocol::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// A folder without Git, with a few files in it.
fn letters(p: &Place, count: usize, size: usize) -> PathBuf {
    let top = p.project().with_file_name("letters");
    write_letters(&top, count, size);
    top
}

fn write_letters(top: &Path, count: usize, size: usize) {
    for n in 0..count {
        let dir = top.join(format!("{}", n % 40));
        std::fs::create_dir_all(&dir).unwrap();
        // Every one is different, and can't be made smaller, like a real letter or photo.
        let mut seed = (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut byte = |_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as u8
        };
        let text: Vec<u8> = (0..size).map(&mut byte).collect();
        std::fs::write(dir.join(format!("{n}.docx")), text).unwrap();
    }
}

fn store(p: &Place) -> PathBuf {
    let desks = std::fs::read_dir(p.data().join("desks")).unwrap();
    desks.flatten().next().unwrap().path()
}

/// Nobody else in Savrion can look at the folder while this is open.
async fn hold(p: &Place) -> std::fs::File {
    let key = store(p).file_name().unwrap().to_string_lossy().into_owned();
    let path = p.data().join("holds").join(format!("desk-{key}"));
    let begun = Instant::now();
    loop {
        let mut how = std::fs::OpenOptions::new();
        how.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut how, 0);
        match how.open(&path) {
            #[cfg(unix)]
            Ok(f) if f.try_lock().is_err() => {}
            Ok(f) => return f,
            Err(_) => {}
        }
        assert!(begun.elapsed() < Duration::from_secs(30));
        sleep(Duration::from_millis(3)).await;
    }
}

/// The commands that really began.
fn began(w: &Window, task: &Id) -> Vec<String> {
    let of = |e: &&Event| e.task == *task;
    let title = |e: &Event| match &e.body {
        Body::StepStarted { step } if step.kind == StepKind::Command => Some(step.title.clone()),
        _ => None,
    };
    w.events.iter().filter(of).filter_map(title).collect()
}

type Unkept = (Vec<String>, Option<String>, bool);

fn unkept(w: &Window, task: &Id) -> Vec<Unkept> {
    let one = |e: &Event| match &e.body {
        Body::StepUnkept {
            files, why, ran, ..
        } if e.task == *task => Some((
            files.iter().map(|f| f.path.clone()).collect(),
            why.clone(),
            *ran,
        )),
        _ => None,
    };
    w.events.iter().filter_map(one).collect()
}

/// What the test agent got back for a step that didn't go.
fn refused(w: &Window, task: &Id) -> Vec<String> {
    let one = |e: &Event| match &e.body {
        Body::StepDone {
            ok: false,
            output: Some(o),
            ..
        } if e.task == *task => Some(o.clone()),
        _ => None,
    };
    w.events.iter().filter_map(one).collect()
}

async fn started(w: &mut Window, top: &Path) -> Id {
    let project = w.add_project(top).await;
    let works = WorksIn::Folder;
    let task = start_in(w, &project.id, "fix it", Setting::OnItsOwn, works).await;
    w.until("the first turn", |w| {
        !matches!(
            w.task(&task).state,
            TaskState::Starting | TaskState::Working
        )
    })
    .await;
    task
}

/// Let the engine finish its pre-message snapshot before taking the desk lock.
/// The fake agent must not request the command until the lock is ours.
fn gated(p: &Place) -> Engine {
    Engine(
        p.command("2", &["--fake"])
            .env("SAVRION_FAKE_COMMAND_GATE", "1")
            .spawn()
            .unwrap(),
    )
}

async fn send_and_hold(p: &Place, w: &mut Window, call: Call) -> std::fs::File {
    let gate = p.data().join("wait-for-desk");
    std::fs::write(&gate, []).unwrap();
    let users = |w: &Window| {
        w.events
            .iter()
            .filter(|e| matches!(e.body, Body::User { .. }))
            .count()
    };
    let before = users(w);
    w.ask(call).await.unwrap();
    w.until("the message", |w| users(w) > before).await;
    let held = hold(p).await;
    std::fs::remove_file(gate).unwrap();
    held
}

/// However long it takes: without a copy nothing runs that can write. What only reads goes on.
#[tokio::test]
async fn a_command_that_can_write_waits_and_one_that_reads_does_not() {
    let p = Place::new();
    let top = letters(&p, 20, 500);
    let _engine = gated(&p);
    let mut w = p.window().await;
    let task = started(&mut w, &top).await;

    let go = |text: &str| send_call(&task, text, When::WhenDone);
    let held = send_and_hold(&p, &mut w, go("run: cat 1/1.docx")).await;
    w.until("the command that reads", |w| {
        began(w, &task).iter().any(|c| c.starts_with("cat 1/"))
    })
    .await;
    assert!(w.task(&task).keeping.is_none());
    drop(held);
    w.state(&task, TaskState::Answered).await;

    let held = send_and_hold(&p, &mut w, go("run: node rewrite.js")).await;
    w.until("the line that it waits", |w| {
        w.task(&task).keeping.is_some()
    })
    .await;
    // Much longer than it ever waited before.
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        let _ = tokio::time::timeout(Duration::from_millis(100), w.hear()).await;
    }
    let runs = |w: &Window| began(w, &task).contains(&"node rewrite.js".to_string());
    assert!(!runs(&w), "it ran without a copy");
    drop(held);
    w.until("the command", runs).await;
    w.until("the line is gone", |w| w.task(&task).keeping.is_none())
        .await;
    assert!(unkept(&w, &task).is_empty());
}

/// The agent is gone by then, so what it asked for never runs, and isn't taken for something that goes on.
#[tokio::test]
async fn after_stop_a_command_that_waited_never_runs() {
    let p = Place::new();
    let top = letters(&p, 20, 500);
    let _engine = gated(&p);
    let mut w = p.window().await;
    let task = started(&mut w, &top).await;
    let call = send_call(&task, "run: node rewrite.js", When::WhenDone);
    let held = send_and_hold(&p, &mut w, call).await;
    w.until("the line that it waits", |w| {
        w.task(&task).keeping.is_some()
    })
    .await;
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.until("the line is gone", |w| w.task(&task).keeping.is_none())
        .await;
    drop(held);
    w.state(&task, TaskState::Stopped).await;
    sleep(Duration::from_millis(500)).await;
    assert!(!began(&w, &task).contains(&"node rewrite.js".to_string()));
    let steps = std::fs::read_to_string(store(&p).join("steps")).unwrap_or_default();
    let count = |word: &str| steps.matches(&format!("\"is\":\"{word}\"")).count();
    assert_eq!(count("begin"), count("end"), "{steps}");
}

/// Savrion can't write in its own folder, as with a full disk. Then the agent hears that, and nobody is asked anything.
#[tokio::test]
async fn without_any_copy_nothing_that_writes_runs() {
    let p = Place::new();
    let top = letters(&p, 5, 500);
    let _engine = gated(&p);
    let mut w = p.window().await;
    let task = started(&mut w, &top).await;
    let call = send_call(&task, "run: node rewrite.js", When::WhenDone);
    let held = send_and_hold(&p, &mut w, call).await;
    let git = store(&p).join("store.git");
    std::fs::rename(&git, git.with_extension("away")).unwrap();
    std::fs::write(&git, "in the way").unwrap();
    // So that there is something to keep.
    std::fs::write(top.join("mine.txt"), "typed just now\n").unwrap();
    drop(held);
    w.until("it's said", |w| !unkept(w, &task).is_empty()).await;
    w.until("the end", |w| {
        !matches!(
            w.task(&task).state,
            TaskState::Starting | TaskState::Working
        )
    })
    .await;
    let said = unkept(&w, &task);
    assert!(said[0].1.is_some() && !said[0].2, "{said:?}");
    assert!(!began(&w, &task).contains(&"node rewrite.js".to_string()));
    assert!(w.task(&task).question.is_none());
    let heard = refused(&w, &task);
    assert!(
        heard.iter().any(|h| h.contains("Nothing was changed")),
        "{heard:?}"
    );
    assert_eq!(read(&top, "mine.txt"), "typed just now\n");
}

/// A film has no copy. The agent hears that once, and decides itself what it does with that.
#[tokio::test]
async fn the_agent_hears_once_which_files_have_no_copy() {
    let p = Place::new();
    let top = letters(&p, 5, 500);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = started(&mut w, &top).await;
    let film = std::fs::File::create(top.join("film.mov")).unwrap();
    film.set_len(101_000_000).unwrap();
    drop(film);
    say(&mut w, &task, "run: node cut.js", TaskState::Answered).await;
    assert!(!began(&w, &task).contains(&"node cut.js".to_string()));
    assert_eq!(
        unkept(&w, &task),
        [(vec!["film.mov".to_string()], None, false)]
    );
    assert!(
        refused(&w, &task)
            .iter()
            .any(|h| h.contains("- film.mov: "))
    );
    say(&mut w, &task, "run: node cut.js", TaskState::Answered).await;
    assert!(began(&w, &task).contains(&"node cut.js".to_string()));
    assert_eq!(unkept(&w, &task).len(), 1);
}

/// The first command comes before all of it has a copy, so it waits and the window can say how far it is.
#[tokio::test]
async fn a_large_folder_shows_how_far_it_is() {
    let p = Place::new();
    // The project of the test agent, so that it really does something. Git doesn't know the letters.
    let top = p.project();
    write_letters(&top, 9000, 12_000);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let works = WorksIn::Folder;
    let task = start_in(&mut w, &project.id, "fix it", Setting::OnItsOwn, works).await;
    let mut last = Keeping { done: 0, of: 0 };
    while began(&w, &task).is_empty() {
        w.hear().await;
        if let Some(k) = w.tasks.get(&task).and_then(|t| t.keeping) {
            assert!(k.done <= k.of, "{k:?}");
            last = k;
        }
    }
    println!("last seen: {last:?}");
    // Nothing that can have a copy is without one now.
    let table = std::fs::read(store(&p).join("table")).unwrap();
    let table = String::from_utf8_lossy(&table);
    assert!(!table.contains("\"later\"") && table.matches(".docx").count() == 9000);
}

/// How long a command waits that can write. The test agent asks for it at once; a real one first thinks for a while, and
/// the copies are made meanwhile.
/// `cargo test -p engine -j 4 --release --test whole how_long_a_command -- --ignored --nocapture`
#[tokio::test]
#[ignore = "makes 24,000 files"]
async fn how_long_a_command_waits() {
    for count in [50, 4000, 20_000] {
        let p = Place::new();
        let top = letters(&p, count, 10_000);
        let _engine = p.start("1000");
        let mut w = p.window().await;
        let sent = Instant::now();
        let task = started(&mut w, &top).await;
        println!("{count} files: the first answer after {:?}", sent.elapsed());
        for what in ["node a.js", "ls -la", "node b.js", "node c.js"] {
            let call = send_call(&task, &format!("run: {what}"), When::WhenDone);
            let begun = Instant::now();
            w.ask(call).await.unwrap();
            let mut most = None;
            while !began(&w, &task).iter().any(|c| c == what) {
                w.hear().await;
                most = w.task(&task).keeping.or(most);
            }
            println!(
                "{count} files, {what}: {:?}, shown: {most:?}",
                begun.elapsed()
            );
            w.state(&task, TaskState::Answered).await;
        }
    }
}
