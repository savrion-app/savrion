//! Where a task stands, for the title and the panel: the branch open in the user's folder, and how far a copy is behind.

use crate::folder::start_in;
use crate::window::*;
use protocol::*;

fn on(branch: &str) -> Option<Head> {
    Some(Head {
        branch: Some(branch.into()),
        commit: None,
    })
}

#[tokio::test]
async fn the_branch_in_the_folder_and_how_far_a_copy_is_behind() {
    let p = Place::new();
    let top = p.project();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let here = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.until("the branch", |w| w.task(&here).head == on("main"))
        .await;
    let copy = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Copy,
    )
    .await;
    w.until("up to date", |w| w.task(&copy).behind == Some(0))
        .await;
    assert_eq!(
        (w.task(&here).behind, w.task(&copy).head.clone()),
        (None, None)
    );
    w.until("both turns", |w| {
        [&here, &copy]
            .iter()
            .all(|t| !matches!(w.task(t).state, TaskState::Working))
    })
    .await;

    // The user commits twice on main, then opens another branch. The window comes to the front.
    for n in 1..=2 {
        std::fs::write(top.join("notes.txt"), format!("{n}\n")).unwrap();
        p.git(&["add", "notes.txt"]);
        p.git(&["commit", "-q", "-m", "notes"]);
    }
    p.git(&["checkout", "-q", "-b", "fix/login"]);
    w.ask(Call::GitLook { task: None }).await.unwrap();
    w.until("behind", |w| w.task(&copy).behind == Some(2)).await;
    w.until("the new branch", |w| w.task(&here).head == on("fix/login"))
        .await;

    // No branch open.
    p.git(&["checkout", "-q", "--detach"]);
    let short = p.git(&["rev-parse", "--short", "HEAD"]);
    w.ask(Call::GitLook { task: None }).await.unwrap();
    let detached = Some(Head {
        branch: None,
        commit: Some(short),
    });
    w.until("the commit", |w| w.task(&here).head == detached)
        .await;

    // Never saved. After a start only a task that a window opens is looked at, without starting its agent.
    drop(w);
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(
        (w.task(&here).head.clone(), w.task(&copy).behind),
        (None, None)
    );
    w.ask(Call::GitLook {
        task: Some(here.clone()),
    })
    .await
    .unwrap();
    w.until("the commit again", |w| w.task(&here).head == detached)
        .await;
    assert_eq!(w.task(&copy).behind, None, "nobody opened this one");
}
