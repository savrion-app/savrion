//! Undo in a task with its own copy, and taking that Undo back: also after a restart, and after a crash halfway.

use crate::window::*;
use protocol::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Windows says "access denied" about a file or folder that is just being removed, until it's really gone.
fn settled<T>(look: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let since = std::time::Instant::now();
    loop {
        match look() {
            Err(e)
                if e.kind() == std::io::ErrorKind::PermissionDenied
                    && since.elapsed().as_secs() < 5 =>
            {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            said => return said,
        }
    }
}

fn all(top: &Path) -> BTreeMap<String, Vec<u8>> {
    fn add(top: &Path, dir: &Path, all: &mut BTreeMap<String, Vec<u8>>) {
        // A Git that a killed engine started can still take something away. What is gone between the list and the look is gone.
        let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
        let list = match settled(|| std::fs::read_dir(dir)) {
            Err(e) if gone(&e) && dir != top => return,
            list => list.unwrap(),
        };
        for e in list.flatten() {
            let path = e.path();
            if path.is_dir() {
                add(top, &path, all);
            } else {
                let name = path.strip_prefix(top).unwrap().to_string_lossy();
                match settled(|| std::fs::read(&path)) {
                    Err(e) if gone(&e) => {}
                    said => drop(all.insert(name.replace('\\', "/"), said.unwrap())),
                }
            }
        }
    }
    let mut found = BTreeMap::new();
    add(top, top, &mut found);
    found
}

fn copy_of(p: &Place, task: &Id) -> PathBuf {
    p.data().join("copies").join(task)
}

/// A task that changed two files, and then somebody made, removed and changed others in its copy.
async fn worked(p: &Place, w: &mut Window) -> (Id, PathBuf) {
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&task, TaskState::Ready).await;
    let copy = copy_of(p, &task);
    std::fs::remove_file(copy.join("test/cart.test.js")).unwrap();
    std::fs::create_dir_all(copy.join("new/deep")).unwrap();
    std::fs::write(copy.join("new/deep/made.bin"), [0u8, 159, 146, 150, 13, 10]).unwrap();
    (task, copy)
}

/// The moment before the first message, which the button under an answer names.
async fn start(w: &mut Window, task: &Id) -> String {
    let first = w.chat(task).await.into_iter().find_map(|e| match e.body {
        Body::Snapshot { commit } => Some(commit),
        _ => None,
    });
    first.unwrap()
}

async fn undo(w: &mut Window, task: &Id, from: &str) -> Undo {
    let call = Call::TaskUndo {
        task: task.clone(),
        from: Some(from.into()),
        files: None,
        look: false,
    };
    match w.ask(call).await {
        Ok(Reply::Undo { undo }) => undo,
        other => panic!("{other:?}"),
    }
}

/// The newest line of an Undo in the chat.
async fn line(w: &mut Window, task: &Id) -> Option<(Undo, String)> {
    let chat = w.chat(task).await;
    chat.into_iter().rev().find_map(|e| match e.body {
        Body::Undone { undo, commit } => Some((undo, commit)),
        _ => None,
    })
}

#[tokio::test]
async fn an_undo_in_a_copy_can_be_taken_back_also_after_a_restart() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let (task, copy) = worked(&p, &mut w).await;
    let (first, there) = (start(&mut w, &task).await, all(&copy));
    let project = |copy: &Path| {
        let mut files = all(copy);
        files.retain(|name, _| name != ".git" && !name.starts_with(".git/"));
        files
    };

    undo(&mut w, &task, &first).await;
    let mut was = all(&p.project());
    was.retain(|name, _| !name.starts_with(".git/"));
    assert_eq!(project(&copy), was);
    w.state(&task, TaskState::Answered).await;

    drop((w, engine));
    let _engine = p.start("50");
    let mut w = p.window().await;
    let (_, commit) = line(&mut w, &task).await.unwrap();
    let back = undo(&mut w, &task, &commit).await;
    assert!(back.left.is_empty(), "{back:?}");
    assert_eq!(all(&copy), there);
    w.state(&task, TaskState::Ready).await;

    // That was an Undo too, so it can be taken back as well.
    let (_, commit) = line(&mut w, &task).await.unwrap();
    undo(&mut w, &task, &commit).await;
    assert_eq!(project(&copy), was);
}

#[tokio::test]
async fn what_changed_after_an_undo_in_a_copy_stays_and_the_chat_says_so() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let (task, copy) = worked(&p, &mut w).await;
    let (first, there) = (start(&mut w, &task).await, all(&copy));
    undo(&mut w, &task, &first).await;
    let (_, commit) = line(&mut w, &task).await.unwrap();
    std::fs::write(copy.join("src/cart.js"), "my own words").unwrap();
    std::fs::write(copy.join("notes.txt"), "mine").unwrap();

    let back = undo(&mut w, &task, &commit).await;
    let left: Vec<&str> = back.left.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(left, ["src/cart.js"]);
    assert_eq!(
        line(&mut w, &task).await.unwrap().0,
        back,
        "the chat says it"
    );
    let mut now = all(&copy);
    assert_eq!(now.remove("notes.txt").unwrap(), b"mine");
    assert_eq!(
        now.insert("src/cart.js".into(), there["src/cart.js"].clone())
            .unwrap(),
        b"my own words"
    );
    assert_eq!(now, there, "all others are back");
}

#[tokio::test]
async fn an_undo_in_a_copy_that_a_crash_cut_off_is_finished_and_can_be_taken_back() {
    let p = Place::new();
    let mut engine = p.start("50");
    let mut w = p.window().await;
    let (task, copy) = worked(&p, &mut w).await;
    let (first, there) = (start(&mut w, &task).await, all(&copy));
    // How long one takes here, on a busy computer too.
    let began = std::time::Instant::now();
    undo(&mut w, &task, &first).await;
    let whole = began.elapsed();
    let older = all(&copy);
    let (_, commit) = line(&mut w, &task).await.unwrap();
    undo(&mut w, &task, &commit).await;
    assert_eq!(all(&copy), there);

    // Kills at moments from before the first file until after the line in the chat.
    let (mut went, mut stayed, mut finished) = (0, 0, 0);
    for n in 0..24u64 {
        if n >= 12 && went > 0 && stayed > 0 {
            break;
        }
        let lines = w
            .chat(&task)
            .await
            .iter()
            .filter(|e| matches!(e.body, Body::Undone { .. }))
            .count();
        let call = Call::TaskUndo {
            task: task.clone(),
            from: Some(first.clone()),
            files: None,
            look: false,
        };
        w.send(90_000 + n, call).await;
        // From before it begins until after its end, and then once more in between.
        let part = if n < 12 { n * 12 } else { (n - 12) * 9 + 4 };
        let wait = whole.as_millis() as u64 * part / 100;
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        drop((w, engine));
        let cut = all(&copy) != older;
        engine = p.start("50");
        w = p.window().await;
        // What was saved is finished by itself.
        let began = std::time::Instant::now();
        loop {
            let store = |e: &Event| matches!(e.body, Body::Undone { .. });
            let now = w.chat(&task).await.iter().filter(|e| store(e)).count();
            assert!(now <= lines + 1, "round {n}: one line for one Undo");
            if all(&copy) == there && now == lines && began.elapsed().as_millis() > 1500 {
                stayed += 1;
                break;
            }
            if all(&copy) == older && now == lines + 1 {
                went += 1;
                finished += i32::from(cut);
                let (_, commit) = line(&mut w, &task).await.unwrap();
                let back = undo(&mut w, &task, &commit).await;
                assert!(back.left.is_empty(), "round {n}: {back:?}");
                break;
            }
            assert!(
                began.elapsed().as_secs() < 30,
                "round {n}: half of an Undo stayed"
            );
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        }
        assert_eq!(all(&copy), there, "round {n}");
    }
    println!("{went} went, {finished} of those after the restart, {stayed} never began");
    assert!(
        went > 0 && stayed > 0,
        "it never crashed in between: {went} and {stayed}"
    );
}
