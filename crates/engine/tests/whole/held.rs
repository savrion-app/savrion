//! What Savrion moved away before a command deleted it belongs to the user, also when the task and the project are gone.

use crate::away::{films, held, run};
use crate::window::*;
use protocol::*;

#[tokio::test]
async fn what_was_moved_away_outlives_its_task_and_its_project() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    let raw = p.project().join("raw");
    run(&mut w, &task, "rm raw/*.mov").await;
    let names = |all: &[Held]| {
        all.iter()
            .map(|h| h.path.replace('\\', "/"))
            .collect::<Vec<_>>()
    };
    let before = held(&mut w).await;
    assert_eq!(before.len(), 4);
    assert!(
        before
            .iter()
            .all(|h| h.task == task && !h.title.is_empty() && h.bytes > 0)
    );

    // Deleted so long ago that the next start removes it for good.
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    w.until("the delete", |w| w.task(&task).deleted.is_some())
        .await;
    // The snapshot for Undo runs Git in the copy. Killed halfway, that Git can keep the copy open on Windows for longer
    // than the next start tries to remove it, and then the task stays until the day after.
    let began = std::time::Instant::now();
    while !snapshot_after_the_turn(&w.chat(&task).await) {
        assert!(began.elapsed().as_secs() < 30, "no snapshot of the delete");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    drop((w, engine));
    {
        let store = store::Store::open(&p.data()).unwrap();
        let (mut old, extra) = store
            .tasks()
            .unwrap()
            .into_iter()
            .find(|(t, _)| t.id == task)
            .unwrap();
        old.deleted = Some("2020-01-01T00:00:00Z".into());
        store.put_task(&old, &extra).unwrap();
    }
    let _engine = p.start("50");
    let mut w = p.window().await;
    // The start removes it. On Windows a file in its copy can still be held for a moment by something that the killed
    // engine started; the start then leaves it for the next day. Ask again, as the start does, until it's gone.
    let began = std::time::Instant::now();
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    while w.tasks.contains_key(&task) {
        assert!(began.elapsed().as_secs() < 60, "the task is never removed");
        // Also brings what the engine said meanwhile. An error is fine: then it was gone already.
        let _ = w.try_ask(Call::TaskDelete { task: task.clone() }).await;
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    assert_eq!(names(&held(&mut w).await), names(&before));

    let project = w.projects.keys().next().unwrap().clone();
    w.ask(Call::ProjectRemove { project }).await.unwrap();
    w.until("no project", |w| w.projects.is_empty()).await;
    let all = held(&mut w).await;
    assert_eq!(names(&all), names(&before));

    // One back and one for good, and the others stay.
    let (first, second) = (&all[0], &all[1]);
    let name = |h: &Held| {
        h.path
            .replace('\\', "/")
            .rsplit('/')
            .next()
            .unwrap()
            .to_string()
    };
    // Something else has its name now, so it goes next to that with another one.
    std::fs::write(raw.join(name(first)), "new").unwrap();
    let back = |name| Call::HeldBack {
        id: first.id.clone(),
        name,
    };
    let taken = w.ask(back(None)).await.unwrap_err();
    assert_eq!(taken.kind, ProblemKind::Taken);
    w.ask(back(Some("another.mov".into()))).await.unwrap();
    assert_eq!(std::fs::read(raw.join(name(first))).unwrap(), b"new");
    assert_eq!(
        std::fs::metadata(raw.join("another.mov")).unwrap().len(),
        first.bytes
    );
    w.ask(Call::HeldDelete {
        id: second.id.clone(),
    })
    .await
    .unwrap();
    assert!(!raw.join(name(second)).exists());
    assert_eq!(names(&held(&mut w).await), names(&all[2..]));

    // The uninstaller asks how much there is, also while an engine runs, and deletes it when the user wants that.
    let line = |arg: &str| {
        let mut c = p.command("50", &[arg]);
        let out = c.stdout(std::process::Stdio::piped()).output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    assert!(
        line("--held").starts_with("2 things, "),
        "{}",
        line("--held")
    );
    assert_eq!(line("--held-delete"), "");
    assert_eq!(line("--held"), "");
    assert!(held(&mut w).await.is_empty());
}
