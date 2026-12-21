//! What deleted tasks leave behind, and how quickly the engine ends after many of them.

use crate::window::*;
use protocol::*;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// Nobody has the file open: then one can open it alone.
#[cfg(windows)]
fn closed(file: &Path, _engine: u32) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(file)
        .is_ok()
}

/// The engine has no descriptor of the file open.
#[cfg(target_os = "linux")]
fn closed(file: &Path, engine: u32) -> bool {
    let Ok(file) = file.canonicalize() else {
        return true;
    };
    std::fs::read_dir(format!("/proc/{engine}/fd"))
        .expect("the engine's descriptors")
        .flatten()
        .all(|fd| std::fs::read_link(fd.path()).ok().as_deref() != Some(file.as_path()))
}

/// macOS has no /proc. The file check runs on Windows and Linux; the timing below runs everywhere.
#[cfg(not(any(windows, target_os = "linux")))]
fn closed(_: &Path, _: u32) -> bool {
    true
}

const SEES_OPEN_FILES: bool = cfg!(any(windows, target_os = "linux"));

async fn ready_tasks(w: &mut Window, project: &Project, n: usize) -> Vec<Id> {
    let mut tasks = vec![];
    for _ in 0..n {
        let task = w.start_task(project, "fix it", Setting::AskMe).await;
        w.allow_all(&task, TaskState::Ready).await;
        w.chat(&task).await;
        tasks.push(task);
    }
    tasks
}

async fn delete_quickly(w: &mut Window, task: &Id) {
    let began = Instant::now();
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    // The snapshot for Undo comes after the reply.
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "the delete took {:?}",
        began.elapsed()
    );
}

#[tokio::test]
async fn deleted_tasks_let_go_of_their_chats_and_the_engine_still_ends_at_once() {
    let p = Place::new();
    let mut engine = p.start("50");
    let id = engine.0.id();
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let file = |w: &Window, task: &Id| {
        p.data()
            .join("chats")
            .join(&w.task(task).chat)
            .join("events.jsonl")
    };

    // Each one deleted lets go of its chat file, once its snapshot is there.
    let first = ready_tasks(&mut w, &project, 6).await;
    for task in &first {
        assert!(
            !SEES_OPEN_FILES || !closed(&file(&w, task), id),
            "an open chat keeps its file"
        );
        delete_quickly(&mut w, task).await;
    }
    for task in &first {
        let began = Instant::now();
        while !closed(&file(&w, task), id) {
            assert!(
                began.elapsed() < Duration::from_secs(30),
                "the chat of a deleted task stays open"
            );
            sleep(Duration::from_millis(50)).await;
        }
        // Where open files can't be seen, wait for the snapshot itself. Elsewhere the file closes only after it.
        while !SEES_OPEN_FILES && !snapshot_after_the_turn(&w.chat(task).await) {
            assert!(began.elapsed() < Duration::from_secs(30), "no snapshot");
            sleep(Duration::from_millis(50)).await;
        }
        let chat = w.chat(task).await;
        assert!(snapshot_after_the_turn(&chat), "no snapshot");
    }

    // Many deletes, and Quit right after: the snapshots don't hold it up, and every delete counts.
    let next = ready_tasks(&mut w, &project, 6).await;
    for task in &next {
        delete_quickly(&mut w, task).await;
    }
    w.ask(Call::EngineStop {}).await.unwrap();
    let began = Instant::now();
    while engine.0.try_wait().unwrap().is_none() {
        let log = || std::fs::read_to_string(p.data().join("engine.log")).unwrap_or_default();
        assert!(
            began.elapsed() < Duration::from_secs(3),
            "the engine took longer than 3 s to end: {}",
            log()
        );
        sleep(Duration::from_millis(20)).await;
    }
    println!("ended {} ms after the reply", began.elapsed().as_millis());
    drop((w, engine));
    let _engine = p.start("50");
    let mut w = p.window().await;
    for task in first.iter().chain(&next) {
        assert!(w.task(task).deleted.is_some(), "a delete was lost");
    }
    w.ask(Call::TaskBringBack {
        task: next[5].clone(),
    })
    .await
    .unwrap();
    w.until("the task", |w| w.task(&next[5]).deleted.is_none())
        .await;
}
