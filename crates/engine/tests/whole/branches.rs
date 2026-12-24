//! Branches through the engine: where a task begins and where its work goes, and opening another one in the user's folder.

use crate::folder::{read, start_in};
use crate::window::*;
use protocol::*;

fn here(name: &str) -> BranchRef {
    BranchRef {
        name: name.into(),
        remote: None,
    }
}

fn at(call: Call, branch: BranchRef) -> Call {
    match call {
        Call::TaskStart {
            project,
            text,
            files,
            agent,
            model,
            subagent_model,
            effort,
            setting,
            works,
            after_plan,
            account,
            send,
            ..
        } => Call::TaskStart {
            project,
            text,
            files,
            agent,
            model,
            subagent_model,
            effort,
            setting,
            works,
            after_plan,
            account,
            send,
            from: Some(branch),
        },
        other => other,
    }
}

async fn list(w: &mut Window, project: &Id) -> Branches {
    let project = project.clone();
    match w.ask(Call::ProjectBranches { project }).await {
        Ok(Reply::Branches { branches }) => branches,
        other => panic!("{other:?}"),
    }
}

pub async fn open(w: &mut Window, project: &Id, name: &str) -> Result<BranchOpened, Problem> {
    let call = Call::ProjectBranchOpen {
        project: project.clone(),
        branch: here(name),
    };
    opened(w.ask(call).await)
}

fn opened(reply: Result<Reply, Problem>) -> Result<BranchOpened, Problem> {
    match reply {
        Ok(Reply::BranchOpened { opened }) => Ok(opened),
        Err(p) => Err(p),
        other => panic!("{other:?}"),
    }
}

/// `release` beside `main`, with one file more.
fn release(p: &Place) {
    p.git(&["switch", "-q", "-c", "release"]);
    std::fs::write(p.project().join("RELEASE.md"), "release\n").unwrap();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", "Release"]);
    p.git(&["switch", "-q", "main"]);
}

#[tokio::test]
async fn a_task_begins_at_another_branch_and_its_work_goes_there() {
    let p = Place::new();
    release(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let call = || start_call(&project, "fix the total", Setting::OnItsOwn);
    let Ok(Reply::Task { task }) = w.ask(at(call(), here("release"))).await else {
        panic!()
    };
    assert_eq!(task.from.as_deref(), Some("release"));
    let id = task.id;
    w.until("the task", |w| w.tasks.contains_key(&id)).await;
    w.state(&id, TaskState::Ready).await;
    w.until("up to date with its own branch", |w| {
        w.task(&id).behind == Some(0)
    })
    .await;
    // The usual one stays the usual one, also when it's named.
    let Ok(Reply::Task { task: usual }) = w.ask(at(call(), here("main"))).await else {
        panic!()
    };
    assert_eq!(usual.from, None);
    assert_eq!(w.projects[&project.id].base.as_deref(), Some("main"));

    let seen = w.seen(&id).await;
    let message = Some("Count the quantity".into());
    let task = id.clone();
    w.ask(Call::TaskMerge {
        task,
        seen,
        message,
    })
    .await
    .unwrap();
    w.state(&id, TaskState::Merging).await;
    assert_eq!(w.task(&id).merge.as_ref().unwrap().into, "release");
    w.until("the end of the merge", |w| {
        w.task(&id).state != TaskState::Merging
    })
    .await;
    assert_eq!(
        (w.task(&id).state, &w.task(&id).problem),
        (TaskState::Merged, &None)
    );
    assert_eq!(
        p.git(&["log", "--format=%s", "release"]),
        "Count the quantity\nRelease\nStart"
    );
    // Nothing of it in the folder, or on the branch that is open there.
    assert_eq!(p.git(&["log", "--format=%s"]), "Start");
    assert_eq!(p.git(&["status", "--porcelain"]), "");
    assert_eq!(p.git(&["branch", "--show-current"]), "main");
}

#[tokio::test]
async fn where_a_task_cant_begin() {
    let p = Place::new();
    release(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let start = || start_call(&project, "fix it", Setting::OnItsOwn);
    for name in ["nothing", "-f", "release~0"] {
        let p = w.ask(at(start(), here(name))).await.unwrap_err();
        assert!(p.text.contains("is gone"), "{p:?}");
    }
    let mut call = at(start(), here("release"));
    if let Call::TaskStart { works, .. } = &mut call {
        *works = Some(WorksIn::Folder);
    }
    let problem = w.ask(call).await.unwrap_err();
    assert!(problem.text.contains("its own copy"), "{problem:?}");
    assert!(w.tasks.is_empty(), "nothing began");
}

#[tokio::test]
async fn another_branch_in_the_folder_only_while_nobody_works_there() {
    let p = Place::new();
    release(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await.id;
    let names = |b: &Branches| {
        let mut n: Vec<String> = b.list.iter().map(|b| b.name.clone()).collect();
        n.sort();
        n
    };
    let all = list(&mut w, &project).await;
    assert_eq!(names(&all), ["main", "release"]);
    assert_eq!(all.open.unwrap().branch.as_deref(), Some("main"));

    // It waits for an answer, so it's in the middle of its work.
    let task = start_in(&mut w, &project, "fix it", Setting::AskMe, WorksIn::Folder).await;
    w.state(&task, TaskState::Question).await;
    let refused = open(&mut w, &project, "release").await.unwrap_err();
    assert_eq!(refused.kind, ProblemKind::FolderBusy);
    assert!(
        refused
            .text
            .contains("works in this folder now. Wait until it's done or stop it"),
        "{refused:?}"
    );
    let new = Call::ProjectBranchNew {
        project: project.clone(),
        name: "mine".into(),
    };
    assert!(w.ask(new.clone()).await.is_err());
    assert_eq!(p.git(&["branch", "--show-current"]), "main");
    assert_eq!(names(&list(&mut w, &project).await), ["main", "release"]);

    // A project that is a part of this one works in the same folder. It has no branches of its own.
    w.ask(Call::TaskStop { task: task.clone() }).await.unwrap();
    w.state(&task, TaskState::Stopped).await;
    // With the files that the pretend agent wants, so that it asks here too.
    let part = p.project().join("part");
    for file in ["package.json", "src/cart.js", "test/cart.test.js"] {
        std::fs::create_dir_all(part.join(file).parent().unwrap()).unwrap();
        std::fs::copy(p.project().join(file), part.join(file)).unwrap();
    }
    let part = w.add_project(&part).await;
    assert_eq!(part.base, None);
    assert_eq!(
        list(&mut w, &part.id).await,
        Branches {
            open: None,
            list: vec![]
        }
    );
    let inside = start_in(&mut w, &part.id, "fix it", Setting::AskMe, WorksIn::Folder).await;
    w.state(&inside, TaskState::Question).await;
    let refused = open(&mut w, &project, "release").await.unwrap_err();
    assert_eq!(refused.kind, ProblemKind::FolderBusy, "{refused:?}");
    assert!(
        refused.text.contains("works in this folder now"),
        "{refused:?}"
    );
    w.ask(Call::TaskStop {
        task: inside.clone(),
    })
    .await
    .unwrap();
    w.state(&inside, TaskState::Stopped).await;

    // Everything stands still, and what isn't committed comes along.
    std::fs::write(p.project().join("package.json"), "mine\n").unwrap();
    let done = open(&mut w, &project, "release").await.unwrap();
    assert_eq!((done.branch.as_str(), done.stuck.len()), ("release", 0));
    assert!(done.along >= 1);
    assert_eq!(read(&p.project(), "RELEASE.md"), "release\n");
    assert_eq!(read(&p.project(), "package.json"), "mine\n");
    w.until("the title knows it", |w| {
        let head = w.task(&task).head.as_ref();
        head.is_some_and(|h| h.branch.as_deref() == Some("release"))
    })
    .await;
    assert_eq!(opened(w.ask(new).await).unwrap().branch, "mine");
    assert_eq!(p.git(&["branch", "--show-current"]), "mine");
    // The branch that new tasks begin at is still the one of the project.
    assert_eq!(w.projects[&project].base.as_deref(), Some("main"));
}

/// Two tasks that go into other branches can't be in each other's way, and a new chat from one goes where that one goes.
#[tokio::test]
async fn a_chat_from_a_task_keeps_its_branch() {
    let p = Place::new();
    release(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let call = start_call(&project, "fix the total", Setting::OnItsOwn);
    let Ok(Reply::Task { task: first }) = w.ask(at(call, here("release"))).await else {
        panic!()
    };
    w.until("the task", |w| w.tasks.contains_key(&first.id))
        .await;
    w.state(&first.id, TaskState::Ready).await;
    let new = Call::TaskBranch {
        task: first.id.clone(),
        upto: None,
    };
    let Ok(Reply::Task { task: second }) = w.ask(new).await else {
        panic!()
    };
    assert_eq!(second.from.as_deref(), Some("release"));
    // Back in the folder, the branch that is open there counts.
    let placed = crate::folder::place(&mut w, &first.id, &project.id, WorksIn::Folder, true)
        .await
        .unwrap();
    assert_eq!(placed.from, None);
}

/// A task for later keeps its branch, also over a restart, and its work goes there.
#[tokio::test]
async fn a_task_for_later_begins_at_its_branch() {
    let p = Place::new();
    release(&p);
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let at = crate::time::millis(&crate::time::after(3_600_000)).unwrap();
    let call = Call::TaskSchedule {
        project: project.id.clone(),
        text: "fix the total".into(),
        files: vec![],
        agent: AgentKind::Fake,
        model: None,
        subagent_model: None,
        effort: None,
        setting: Setting::OnItsOwn,
        at,
        works: Some(WorksIn::Copy),
        after_plan: None,
        account: Some(String::new()),
        send: None,
        from: Some(here("release")),
    };
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    assert_eq!(task.from.as_deref(), Some("release"));
    drop(w);
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = w.task(&task.id).clone();
    assert_eq!(task.from.as_deref(), Some("release"));
    let q = &task.queue[0];
    w.ask(Call::QueueApprove {
        task: task.id.clone(),
        queued: q.id.clone(),
        revision: q.schedule.as_ref().unwrap().revision.clone(),
    })
    .await
    .unwrap();
    w.allow_all(&task.id, TaskState::Ready).await;
    w.until("up to date with its own branch", |w| {
        w.task(&task.id).behind == Some(0)
    })
    .await;
    let copy = p.data().join("copies").join(&task.id);
    assert_eq!(read(&copy, "RELEASE.md"), "release\n");
}

/// Savrion 0.1.2 doesn't show such a task and removes the files of tasks that it doesn't know, unless their list has an
/// empty line. That is there at once: after a power cut nothing can write it anymore.
#[tokio::test]
async fn an_older_savrion_keeps_what_was_sent_to_a_task_of_another_branch() {
    let p = Place::new();
    release(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let mut kept = vec![];
    for name in ["first.txt", "later.txt"] {
        let (name, data) = (name.into(), "aGk=".into());
        let Ok(Reply::Text { text }) = w.ask(Call::FileKeep { name, data }).await else {
            panic!()
        };
        kept.push(text);
    }
    let mut call = at(
        start_call(&project, "fix the total", Setting::OnItsOwn),
        here("release"),
    );
    if let Call::TaskStart { files, .. } = &mut call {
        *files = vec![kept[0].clone()];
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    let list = |file: &str| {
        let dir = std::path::Path::new(file).parent().unwrap();
        std::fs::read_to_string(dir.with_extension("task")).unwrap()
    };
    assert_eq!(list(&kept[0]), format!("{}\n\n", task.id));
    w.until("the task", |w| w.tasks.contains_key(&task.id))
        .await;
    w.state(&task.id, TaskState::Ready).await;
    let more = Call::TaskSend {
        task: task.id.clone(),
        text: "and this".into(),
        files: vec![kept[1].clone()],
        when: When::WhenDone,
        until: None,
        limit: None,
        send: None,
    };
    w.ask(more).await.unwrap();
    assert_eq!(list(&kept[1]), format!("{}\n\n", task.id));
}
