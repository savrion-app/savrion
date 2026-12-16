//! A task that doesn't fit anymore: the agent puts both together in its copy, the user looks and merges.

use crate::window::*;
use protocol::*;
use std::path::PathBuf;

const CART: &str = "src/cart.js";

/// Work in the copy, made by hand: these tests are about what happens after it.
fn write(p: &Place, task: &Id, file: &str, text: &str) {
    std::fs::write(copy(p, task).join(file), text).unwrap();
}

fn copy(p: &Place, task: &Id) -> PathBuf {
    p.data().join("copies").join(task)
}

fn read(p: &Place, task: &Id, file: &str) -> String {
    std::fs::read_to_string(copy(p, task).join(file)).unwrap()
}

fn commit(p: &Place, message: &str, file: &str, text: &str) {
    std::fs::write(p.project().join(file), text).unwrap();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", message]);
}

fn solve(task: &Id, text: Option<&str>) -> Call {
    Call::TaskSolve {
        task: task.clone(),
        text: text.map(String::from),
    }
}

fn back(task: &Id) -> Call {
    Call::TaskSolveBack { task: task.clone() }
}

async fn merge(w: &mut Window, task: &Id) -> Result<Reply, Problem> {
    let call = Call::TaskMerge {
        task: task.clone(),
        seen: w.seen(task).await,
        message: Some("Both".into()),
    };
    w.ask(call).await?;
    w.ask(Call::TaskMergeNow { task: task.clone() }).await
}

fn stage(w: &Window, task: &Id) -> Option<SolveStage> {
    w.tasks.get(task)?.solve.as_ref().map(|s| s.stage)
}

async fn until(w: &mut Window, task: &Id, wanted: Option<SolveStage>) {
    w.until(&format!("{wanted:?}"), |w| stage(w, task) == wanted)
        .await;
}

/// A task with one line in the cart, and a commit of the user at the same place.
async fn clash(p: &Place, w: &mut Window, setting: Setting) -> Id {
    let project = w.add_project(&p.project()).await;
    let task = ready(p, w, &project, setting, "// task").await;
    let cart = std::fs::read_to_string(p.project().join(CART)).unwrap();
    commit(
        p,
        "Say whose it is\n\nThe lawyers asked.",
        CART,
        &format!("// user\n{cart}"),
    );
    task
}

async fn ready(p: &Place, w: &mut Window, project: &Project, setting: Setting, line: &str) -> Id {
    let task = w.start_task(project, "fix it", setting).await;
    w.allow_all(&task, TaskState::Ready).await;
    let cart = read(p, &task, CART);
    write(p, &task, CART, &format!("{line}\n{cart}"));
    // As after a change in the terminal: the next count sees it.
    w.ask(send_call(&task, "append notes.js", When::AfterStep))
        .await
        .unwrap();
    w.until("more work", |w| w.task(&task).state != TaskState::Ready)
        .await;
    w.allow_all(&task, TaskState::Ready).await;
    task
}

fn no_marks(p: &Place) {
    let text = p.git(&["show", "HEAD:src/cart.js"]);
    assert!(
        text.contains("// user") && text.contains("// task"),
        "{text}"
    );
    assert!(!text.contains("<<<<<<<") && !text.contains("=======") && !text.contains(">>>>>>>"));
}

#[tokio::test]
async fn the_agent_solves_it_and_the_user_merges() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = clash(&p, &mut w, Setting::AskMe).await;
    let _ = merge(&mut w, &task).await;
    until(&mut w, &task, Some(SolveStage::Found)).await;
    w.state(&task, TaskState::Ready).await;
    let s = w.task(&task).solve.clone().unwrap();
    assert_eq!((s.into.as_str(), s.github, s.back), ("main", false, false));
    assert_eq!(
        (s.files.len(), s.files[0].path.as_str(), s.files[0].kind),
        (1, CART, ClashKind::Lines)
    );
    assert_eq!(
        (s.commits[0].title.as_str(), s.commits[0].text.as_str()),
        ("Say whose it is", "The lawyers asked.")
    );

    let project = w.task(&task).project.clone();
    let command = "node -e \"process.exit(0)\"".to_string();
    let checks = CheckList {
        checks: vec![OwnCheck {
            kind: CheckKind::Test,
            command: command.clone(),
        }],
        seconds: 60,
    };
    w.ask(Call::ProjectChecksSet { project, checks })
        .await
        .unwrap();
    let head = p.git(&["rev-parse", "HEAD"]);
    w.ask(solve(&task, None)).await.unwrap();
    w.until("the work", |w| w.task(&task).state != TaskState::Ready)
        .await;
    let asked = w.allow_all(&task, TaskState::Ready).await;
    assert!(!asked.is_empty(), "the edits are asked as always");
    until(&mut w, &task, Some(SolveStage::Solved)).await;
    let s = w.task(&task).solve.clone().unwrap();
    assert_eq!(
        (s.files[0].kept, &s.files[0].left, s.back),
        (Some(Kept::Both), &None, true)
    );
    assert!(
        s.files[0]
            .said
            .as_ref()
            .unwrap()
            .starts_with("kept the lines of both"),
        "{:?}",
        s.files
    );
    assert_eq!(s.checks, std::slice::from_ref(&command));
    // The checks of the user ran by themselves, and nothing merged.
    w.until("the check", |w| {
        let t = w.task(&task);
        t.running_checks.is_none() && t.checks.iter().any(|c| c.by == CheckBy::User && c.ok)
    })
    .await;
    assert_eq!(p.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(w.task(&task).state, TaskState::Ready);

    // Undo in the 10 seconds, and then for real.
    let call = Call::TaskMerge {
        task: task.clone(),
        seen: w.seen(&task).await,
        message: None,
    };
    w.ask(call).await.unwrap();
    w.ask(Call::TaskMergeUndo { task: task.clone() })
        .await
        .unwrap();
    w.state(&task, TaskState::Ready).await;
    assert_eq!(p.git(&["rev-parse", "HEAD"]), head);
    merge(&mut w, &task).await.unwrap();
    w.state(&task, TaskState::Merged).await;
    assert_eq!(stage(&w, &task), None);
    no_marks(&p);
    assert_eq!(
        p.git(&["log", "-3", "--format=%s"]),
        "Both\nSay whose it is\nStart"
    );
}

#[tokio::test]
async fn an_agent_that_leaves_marks_cant_be_merged_and_can_go_back() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let task = clash(&p, &mut w, Setting::OnItsOwn).await;
    let mine = read(&p, &task, CART);
    w.ask(solve(&task, Some("leave the marks"))).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Left)).await;
    let chat = w.chat(&task).await;
    let own = |e: &&Event| matches!(&e.body, Body::User { text, .. } if text == "leave the marks");
    assert_eq!(
        chat.iter().filter(own).count(),
        1,
        "the user sees only their own words"
    );
    assert!(read(&p, &task, CART).contains("<<<<<<< "));
    let head = p.git(&["rev-parse", "HEAD"]);
    let said = merge(&mut w, &task).await.unwrap_err();
    assert_eq!(said.kind, ProblemKind::MergeConflict);
    assert_eq!(p.git(&["rev-parse", "HEAD"]), head);

    // Also after Savrion started again.
    drop((w, engine));
    let _engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(stage(&w, &task), Some(SolveStage::Left));
    assert_eq!(
        merge(&mut w, &task).await.unwrap_err().kind,
        ProblemKind::MergeConflict
    );
    w.ask(back(&task)).await.unwrap();
    assert_eq!(read(&p, &task, CART), mine);
    until(&mut w, &task, Some(SolveStage::Found)).await;
    assert!(!w.task(&task).solve.as_ref().unwrap().back);

    // And now it goes well. After Left the same button would go on with what is there.
    w.ask(solve(&task, Some("leave the marks"))).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Left)).await;
    w.ask(solve(&task, None)).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Solved)).await;
    w.until("no turn", |w| w.task(&task).state == TaskState::Ready)
        .await;
    merge(&mut w, &task).await.unwrap();
    w.state(&task, TaskState::Merged).await;
    no_marks(&p);
}

#[tokio::test]
async fn stop_in_the_middle_and_a_crash_in_the_middle() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let task = clash(&p, &mut w, Setting::OnItsOwn).await;
    let mine = read(&p, &task, CART);
    w.ask(solve(&task, Some("slowly"))).await.unwrap();
    w.until("the turn", |w| w.task(&task).state == TaskState::Working)
        .await;
    assert_eq!(stage(&w, &task), Some(SolveStage::Working));
    assert!(w.ask(back(&task)).await.is_err(), "not while it works");
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.state(&task, TaskState::Stopped).await;
    assert!(merge(&mut w, &task).await.is_err());
    w.ask(back(&task)).await.unwrap();
    assert_eq!(read(&p, &task, CART), mine);
    w.state(&task, TaskState::Ready).await;
    until(&mut w, &task, Some(SolveStage::Found)).await;

    // The engine is killed while the agent works.
    w.ask(solve(&task, Some("slowly"))).await.unwrap();
    w.until("the turn", |w| w.task(&task).state == TaskState::Working)
        .await;
    drop((w, engine));
    let engine = p.start("50");
    let mut w = p.window().await;
    assert_eq!(
        (w.task(&task).state, stage(&w, &task)),
        (TaskState::Stopped, Some(SolveStage::Working))
    );
    // Continue: the agent hears again what it was doing.
    w.ask(Call::TaskContinue { task: task.clone() })
        .await
        .unwrap();
    until(&mut w, &task, Some(SolveStage::Solved)).await;
    assert!(!read(&p, &task, CART).contains("<<<<<<<"));
    w.ask(back(&task)).await.unwrap();
    assert_eq!(read(&p, &task, CART), mine);
    until(&mut w, &task, Some(SolveStage::Found)).await;

    // And at any moment while both come together.
    let mut engine = engine;
    for wait in [0, 60, 150, 300, 450, 700] {
        w.send(9_000_000, solve(&task, Some("slowly"))).await;
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        drop((w, engine));
        engine = p.start("50");
        w = p.window().await;
        let t = w.task(&task).clone();
        assert!(!matches!(t.state, TaskState::Failed), "{t:?}");
        if stage(&w, &task) == Some(SolveStage::Working) {
            w.ask(back(&task)).await.unwrap();
            until(&mut w, &task, Some(SolveStage::Found)).await;
        }
        assert_eq!(stage(&w, &task), Some(SolveStage::Found), "after {wait} ms");
        assert_eq!(read(&p, &task, CART), mine, "after {wait} ms");
    }
    w.ask(solve(&task, None)).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Solved)).await;
}

#[tokio::test]
async fn main_goes_on_while_the_agent_works() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = clash(&p, &mut w, Setting::OnItsOwn).await;
    w.ask(solve(&task, None)).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Working)).await;
    let cart = std::fs::read_to_string(p.project().join(CART)).unwrap();
    commit(&p, "Again", CART, &cart.replace("// user", "// user again"));
    w.until("found again", |w| {
        w.task(&task)
            .solve
            .as_ref()
            .is_some_and(|s| s.stage == SolveStage::Found && s.back)
    })
    .await;
    w.until("ready", |w| w.task(&task).state == TaskState::Ready)
        .await;
    w.ask(solve(&task, None)).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Solved)).await;
    w.until("ready", |w| w.task(&task).state == TaskState::Ready)
        .await;
    merge(&mut w, &task).await.unwrap();
    w.state(&task, TaskState::Merged).await;
    no_marks(&p);
    assert!(
        p.git(&["show", "HEAD:src/cart.js"])
            .contains("// user again")
    );
}

#[tokio::test]
async fn two_tasks_at_the_same_lines_are_one_question() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let a = ready(&p, &mut w, &project, Setting::OnItsOwn, "// task a").await;
    let b = ready(&p, &mut w, &project, Setting::OnItsOwn, "// task b").await;
    w.until("the warning", |w| !w.clashes.is_empty()).await;
    let c = w.clashes[0].clone();
    assert_eq!(
        (w.clashes.len(), &c.tasks, &c.first),
        (1, &vec![a.clone(), b.clone()], &None)
    );
    assert!(c.files.iter().any(|f| f == CART), "{:?}", c.files);
    // It comes before anything went wrong with one of them.
    assert_eq!((stage(&w, &a), stage(&w, &b)), (None, None));

    let answer = Call::ClashAnswer {
        id: c.id.clone(),
        first: Some(a.clone()),
        text: Some("Keep both lines".into()),
    };
    w.ask(answer).await.unwrap();
    w.until("the answer", |w| {
        w.clashes.first().is_some_and(|c| c.first.is_some())
    })
    .await;
    let head = p.git(&["rev-parse", "HEAD"]);
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert_eq!(
        p.git(&["rev-parse", "HEAD"]),
        head,
        "an answer merges nothing by itself"
    );
    merge(&mut w, &a).await.unwrap();
    w.state(&a, TaskState::Merged).await;
    // The user asked for this: the second goes on top of the first, with their words.
    until(&mut w, &b, Some(SolveStage::Solved)).await;
    assert!(w.clashes.is_empty());
    let chat = w.chat(&b).await;
    assert!(
        chat.iter()
            .any(|e| matches!(&e.body, Body::User { text, .. } if text == "Keep both lines"))
    );
    w.until("ready", |w| w.task(&b).state == TaskState::Ready)
        .await;
    merge(&mut w, &b).await.unwrap();
    w.state(&b, TaskState::Merged).await;
    let text = p.git(&["show", "HEAD:src/cart.js"]);
    assert!(
        text.contains("// task a") && text.contains("// task b") && !text.contains("<<<<<<<"),
        "{text}"
    );
}

#[tokio::test]
async fn it_is_found_before_a_merge_and_the_user_can_edit_meanwhile() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = clash(&p, &mut w, Setting::OnItsOwn).await;
    // Nobody pressed Merge. Another task that ends makes it look.
    let project = w.projects.values().next().unwrap().clone();
    let other = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&other, TaskState::Ready).await;
    until(&mut w, &task, Some(SolveStage::Found)).await;
    assert_eq!(w.task(&task).state, TaskState::Ready);

    w.ask(solve(&task, None)).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Solved)).await;
    w.until("ready", |w| w.task(&task).state == TaskState::Ready)
        .await;
    // The user takes one side by hand, and adds a file. That is what merges.
    let cart = read(&p, &task, CART).replace("// task\n", "// task, by hand\n");
    write(&p, &task, CART, &cart);
    write(&p, &task, "mine.txt", "by hand\n");
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    w.seen(&task).await;
    w.until("the file", |w| {
        w.files[&task].0.iter().any(|f| f == "mine.txt")
    })
    .await;
    merge(&mut w, &task).await.unwrap();
    w.state(&task, TaskState::Merged).await;
    no_marks(&p);
    assert!(
        p.git(&["show", "HEAD:src/cart.js"])
            .contains("// task, by hand")
    );
    assert_eq!(p.git(&["show", "HEAD:mine.txt"]), "by hand");
}

#[tokio::test]
async fn marks_that_the_user_puts_back_stop_the_merge() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = clash(&p, &mut w, Setting::OnItsOwn).await;
    let chat = w.chat(&task).await;
    let before = chat.iter().find_map(|e| match &e.body {
        Body::Snapshot { commit } => Some(commit.clone()),
        _ => None,
    });
    w.ask(solve(&task, None)).await.unwrap();
    until(&mut w, &task, Some(SolveStage::Solved)).await;
    w.until("ready", |w| w.task(&task).state == TaskState::Ready)
        .await;
    // That moment was without the code of the project, so undoing to it would take that away again.
    let call = Call::TaskRestore {
        task: task.clone(),
        commit: before.unwrap(),
    };
    let said = w.ask(call).await.unwrap_err();
    assert!(said.text.contains("Put it back"), "{said:?}");
    let good = read(&p, &task, CART);
    write(
        &p,
        &task,
        CART,
        &format!("<<<<<<< main\na\n=======\nb\n>>>>>>> task\n{good}"),
    );
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    let head = p.git(&["rev-parse", "HEAD"]);
    let seen = w.seen(&task).await;
    let call = Call::TaskMerge {
        task: task.clone(),
        seen,
        message: None,
    };
    if w.ask(call).await.is_ok() {
        let _ = w.ask(Call::TaskMergeNow { task: task.clone() }).await;
    }
    until(&mut w, &task, Some(SolveStage::Left)).await;
    assert_eq!(p.git(&["rev-parse", "HEAD"]), head);
}
