//! `@` in the message box, asked by a window.

use super::*;

async fn find(
    w: &mut Window,
    project: &Project,
    task: Option<&Id>,
    text: &str,
) -> (Vec<String>, bool) {
    let call = Call::FilesFind {
        project: project.id.clone(),
        task: task.cloned(),
        text: text.into(),
        first: vec![],
        limit: 50,
    };
    let Ok(Reply::Found { hits, fresh }) = w.ask(call).await else {
        panic!()
    };
    (hits.into_iter().map(|h| h.path).collect(), fresh)
}

// Search gives recent edits a boost. The order Git writes the fixture files
// should not decide which of the two "cart" names is the better match.
fn same_age(root: &std::path::Path) {
    let now = std::time::SystemTime::now() - Duration::from_secs(60);
    for path in ["package.json", "src/cart.js", "test/cart.test.js"] {
        std::fs::File::options()
            .write(true)
            .open(root.join(path))
            .unwrap()
            .set_modified(now)
            .unwrap();
    }
}

#[tokio::test]
async fn a_recent_edit_can_put_the_longer_cart_name_first() {
    let p = Place::new();
    same_age(&p.project());
    // Put the test file two places ahead of src/cart.js in the recent files.
    // The tied names package.json and src/cart.js are sorted alphabetically.
    std::fs::File::options()
        .write(true)
        .open(p.project().join("test/cart.test.js"))
        .unwrap()
        .set_modified(std::time::SystemTime::now())
        .unwrap();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    assert_eq!(
        find(&mut w, &project, None, "cart").await.0[0],
        "test/cart.test.js"
    );
}

#[tokio::test]
async fn names_of_the_project_and_then_of_the_copy() {
    let p = Place::new();
    same_age(&p.project());
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    assert_eq!(
        find(&mut w, &project, None, "cart").await.0[0],
        "src/cart.js"
    );
    // As long as you didn't choose a copy for it, a new task has what is in your folder, also what you didn't commit.
    std::fs::write(p.project().join("src/yours.js"), "x").unwrap();
    let began = Instant::now();
    while find(&mut w, &project, None, "yours").await.0 != ["src/yours.js"] {
        assert!(began.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(100)).await;
    }
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let copy = p.data().join("copies").join(&task);
    same_age(&copy);
    assert_eq!(
        find(&mut w, &project, Some(&task), "cart").await.0[0],
        "src/cart.js"
    );

    // New files of the agent are there a moment later, and the window hears that it should ask again.
    std::fs::write(copy.join("src/Cart drawer.js"), "x").unwrap();
    std::fs::write(copy.join(".env"), "KEY=sk_live_find0001").unwrap();
    sleep(Duration::from_secs(2)).await;
    let (_, fresh) = find(&mut w, &project, Some(&task), "drawer").await;
    assert!(!fresh);
    let began = Instant::now();
    while find(&mut w, &project, Some(&task), "drawer").await.0 != ["src/Cart drawer.js"] {
        assert!(began.elapsed() < Duration::from_secs(10));
        sleep(Duration::from_millis(100)).await;
    }
    assert!(
        find(&mut w, &project, Some(&task), ".env")
            .await
            .0
            .iter()
            .all(|p| p != ".env")
    );
    // A new task in its own copy has neither that nor what you didn't commit yet.
    assert!(find(&mut w, &project, None, "drawer").await.0.is_empty());
    sleep(Duration::from_secs(3)).await;
    assert!(find(&mut w, &project, None, "yours").await.0.is_empty());

    // What the agent said it knows is there for a window that comes later too.
    let late = p.window().await;
    let list = late.skills.iter().find(|l| l.project == project.id);
    assert_eq!(
        list.map(|l| (l.agent, l.skills[0].name.as_str())),
        Some((AgentKind::Fake, "release-notes"))
    );
}
