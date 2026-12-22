//! What an agent started and that goes on after its turn: real websites in PowerShell, each on a free port.
#![cfg(windows)]

use crate::folder::{files, place, read, start_in, undo};
use crate::window::*;
use protocol::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// Answers every visit. What the visit asks for, it does: `/write` adds a line to `visits.txt`, `/hold` keeps `held.txt`
/// open so that nobody else can read it, `/pipe` tries to get into the engine, `/leave` ends it with a last line.
const SERVE: &str = r#"param($port, $hold)
if ($hold) { $held = [IO.File]::Open("$PWD\held.txt", 'OpenOrCreate', 'ReadWrite', 'None'); $held.WriteByte(65); $held.Flush() }
$l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $port); $l.Start()
while ($true) {
  $c = $l.AcceptTcpClient(); $s = $c.GetStream(); $b = New-Object byte[] 4096
  $ask = [Text.Encoding]::ASCII.GetString($b, 0, $s.Read($b, 0, 4096)); $say = 'play'
  if ($ask -match '^GET /write') { Add-Content visits.txt 'a visit' }
  if ($ask -match '^GET /hold') { $held = [IO.File]::Open("$PWD\held.txt", 'OpenOrCreate', 'ReadWrite', 'None'); $held.WriteByte(65); $held.Flush() }
  if ($ask -match '^GET /pipe') {
    try {
      $p = New-Object IO.Pipes.NamedPipeClientStream('.', $env:THE_PIPE, 'InOut'); $p.Connect(5000)
      $say = "read $($p.ReadByte())"
    } catch { $say = 'no pipe' }
  }
  $o = [Text.Encoding]::ASCII.GetBytes("HTTP/1.0 200 OK`r`n`r`n$say"); $s.Write($o, 0, $o.Length); $c.Close()
  if ($ask -match '^GET /leave') { 'this is the end'; exit 3 }
}
"#;

fn free() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn visit(port: u16, what: &str) -> Option<String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    s.write_all(format!("GET /{what} HTTP/1.0\r\n\r\n").as_bytes())
        .ok()?;
    let mut all = String::new();
    s.read_to_string(&mut all).ok()?;
    Some(all.rsplit('\n').next()?.to_string())
}

async fn closes(port: u16) {
    let until = Instant::now() + Duration::from_secs(10);
    while visit(port, "").is_some() {
        assert!(Instant::now() < until, "{port} still answers");
        sleep(Duration::from_millis(50)).await;
    }
}

/// As agents do it: the command is done at once, and what it started goes on without a parent.
fn serve(port: u16) -> String {
    format!(
        "serve: Start-Process powershell -WindowStyle Hidden -ArgumentList \
         '-NoProfile','-NonInteractive','-File','serve.ps1','{port}'; Start-Sleep 99 || Play it at http://localhost:{port}/snake.html."
    )
}

fn with_server(p: &Place) {
    std::fs::write(p.project().join("serve.ps1"), SERVE).unwrap();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", "A server"]);
}

async fn running(w: &mut Window, task: &Id, port: u16) -> Program {
    let name = format!("localhost:{port}");
    w.until("it runs", |w| {
        one(w, task, &name).is_some_and(|p| p.state == ProgramState::Running)
    })
    .await;
    one(w, task, &name).unwrap().clone()
}

/// One more turn, with a yes to every question.
async fn more(w: &mut Window, task: &Id, text: &str) {
    let over = |w: &Window| {
        let done = |e: &&Event| e.task == *task && matches!(e.body, Body::TurnDone { .. });
        w.events.iter().filter(done).count()
    };
    let (before, mut asked) = (over(w), vec![]);
    w.ask(send_call(task, text, When::WhenDone)).await.unwrap();
    loop {
        let new = |w: &Window| {
            w.tasks[task]
                .question
                .clone()
                .filter(|q| !asked.contains(&q.id))
        };
        w.until("the turn", |w| over(w) > before || new(w).is_some())
            .await;
        let Some(q) = new(w) else { return };
        w.answer(task, &q.id, &q.parts[0].answers[0].id).await;
        asked.push(q.id);
    }
}

fn one<'a>(w: &'a Window, task: &Id, name: &str) -> Option<&'a Program> {
    w.tasks[task].programs.iter().find(|p| p.name == name)
}

#[tokio::test]
async fn update_needs_consent_for_a_website_started_after_the_calm_check() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let Ok(Reply::Calm { calm }) = w.ask(Call::EngineCalm {}).await else {
        panic!()
    };
    assert!(calm.runs.is_empty());
    let port = free();
    let task = start_in(
        &mut w,
        &project.id,
        &serve(port),
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&task, TaskState::Answered).await;
    running(&mut w, &task, port).await;
    let stop = serde_json::from_str(r#"{"cmd":"engine.stopForUpdate","args":{}}"#).unwrap();
    let Ok(Reply::Calm { calm }) = w.ask(stop).await else {
        panic!("the update must ask before closing the website")
    };
    assert!(!calm.runs.is_empty());
    assert_eq!(visit(port, "").as_deref(), Some("play"));
    w.ask(Call::EngineStop {}).await.unwrap();
    closes(port).await;
}

/// The agent of the chat goes to sleep. The website doesn't, and the user still sees it and can stop it.
#[tokio::test]
async fn a_website_outlives_the_sleep_of_its_agent_and_can_be_stopped_then() {
    let p = Place::new();
    with_server(&p);
    let list = p.data().with_file_name("starts.txt");
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_STARTS", &list)
        .env("SAVRION_FAKE_SLEEP", "2000");
    let _engine = Engine(c.spawn().unwrap());
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let port = free();
    let (on, works) = (Setting::OnItsOwn, WorksIn::Folder);
    let task = start_in(&mut w, &project.id, &serve(port), on, works).await;
    w.allow_all(&task, TaskState::Answered).await;
    running(&mut w, &task, port).await;
    let ended = || std::fs::read_to_string(&list).is_ok_and(|all| all.lines().any(|l| l == "end"));
    let late = Instant::now() + Duration::from_secs(20);
    while !ended() {
        assert!(Instant::now() < late, "the agent stays");
        sleep(Duration::from_millis(50)).await;
    }

    assert_eq!(visit(port, "").as_deref(), Some("play"));
    // Also in a window that opens now, and in the list of what takes memory.
    drop(w);
    let mut w = p.window().await;
    let shown = running(&mut w, &task, port).await;
    let Ok(Reply::Resources { resources }) = w.ask(Call::ResourcesRead {}).await else {
        panic!()
    };
    let mut loads = resources.loads.iter();
    let load = loads.find(|l| l.task.as_ref() == Some(&task)).unwrap();
    assert_eq!(load.goes_on.len(), 1);

    let stop = Call::TaskProgramStop {
        task: task.clone(),
        program: shown.id.clone(),
    };
    w.ask(stop).await.unwrap();
    closes(port).await;
    w.until("it says so", |w| {
        one(w, &task, &shown.name).is_some_and(|p| p.state == ProgramState::Stopped)
    })
    .await;
}

#[tokio::test]
async fn a_website_goes_on_until_the_user_stops_it() {
    let p = Place::new();
    with_server(&p);
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let (a, b) = (free(), free());
    let first = start_in(
        &mut w,
        &project.id,
        &serve(a),
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&first, TaskState::Answered).await;
    let second = start_in(
        &mut w,
        &project.id,
        &serve(b),
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&second, TaskState::Answered).await;
    let one_of = running(&mut w, &first, a).await;
    assert_eq!(
        one_of.address.as_deref(),
        Some(format!("http://localhost:{a}/snake.html").as_str())
    );
    let command = format!("powershell -NoProfile -NonInteractive -File serve.ps1 {a}");
    assert_eq!(one_of.command.as_deref(), Some(command.as_str()));
    assert_eq!(visit(a, "").as_deref(), Some("play"));
    let other = running(&mut w, &second, b).await;

    // Each counts for its own task, also in the same folder.
    let Ok(Reply::Resources { resources }) = w.ask(Call::ResourcesRead {}).await else {
        panic!()
    };
    for (task, port) in [(&first, a), (&second, b)] {
        let load = resources
            .loads
            .iter()
            .find(|l| l.task.as_ref() == Some(task))
            .unwrap();
        assert_eq!(load.goes_on.len(), 1);
        assert!(
            load.goes_on[0].name == format!("localhost:{port}") && load.goes_on[0].memory > 1 << 20
        );
        assert!(load.memory >= load.goes_on[0].memory);
    }

    // A window that opens later sees it too, and another message doesn't end it. Stop neither.
    let mut w = {
        drop(w);
        p.window().await
    };
    running(&mut w, &first, a).await;
    more(&mut w, &first, "run: npm test").await;
    let c = free();
    w.ask(send_call(
        &first,
        &format!(
            "serve: ./serve.ps1 {c}; || It runs at http://localhost:{}/",
            free()
        ),
        When::WhenDone,
    ))
    .await
    .unwrap();
    w.until("the third", |w| {
        w.tasks[&first].state == TaskState::Working || w.tasks[&first].question.is_some()
    })
    .await;
    let until = Instant::now() + Duration::from_secs(20);
    while visit(c, "").is_none() {
        assert!(Instant::now() < until);
        if let Some(q) = w.tasks[&first].question.clone() {
            w.answer(&first, &q.id, &q.parts[0].answers[0].id).await;
        }
        sleep(Duration::from_millis(100)).await;
    }
    w.ask(Call::TaskStop {
        task: first.clone(),
    })
    .await
    .unwrap();
    closes(c).await;
    assert_eq!(
        visit(a, "").as_deref(),
        Some("play"),
        "Stop ended the one of an earlier turn"
    );

    // The user stops one. The other task's goes on.
    let stop = Call::TaskProgramStop {
        task: first.clone(),
        program: one_of.id.clone(),
    };
    w.ask(stop).await.unwrap();
    assert!(visit(a, "").is_none() && visit(b, "").is_some());
    let name = format!("localhost:{a}");
    w.until("stopped", |w| {
        one(w, &first, &name).is_some_and(|p| p.state == ProgramState::Stopped)
    })
    .await;
    // And starts it again.
    let start = Call::TaskProgramStart {
        task: first.clone(),
        program: one_of.id.clone(),
    };
    w.ask(start.clone()).await.unwrap();
    assert_eq!(running(&mut w, &first, a).await.id, one_of.id);
    assert_eq!(visit(a, "").as_deref(), Some("play"));

    // It ends by itself, and its last line says why.
    visit(a, "leave");
    w.until("ended", |w| {
        one(w, &first, &name).is_some_and(|p| p.state == ProgramState::Stopped)
    })
    .await;
    assert_eq!(
        one(&w, &first, &name).unwrap().why.as_deref(),
        Some("this is the end")
    );
    // Something else takes its place: that is said, and it can't start.
    let mine = TcpListener::bind(("127.0.0.1", a)).unwrap();
    w.ask(Call::TaskProgramLook {
        task: first.clone(),
    })
    .await
    .unwrap();
    w.until("the other", |w| {
        one(w, &first, &name).is_some_and(|p| p.state == ProgramState::Other)
    })
    .await;
    w.ask(start.clone()).await.unwrap();
    w.until("why", |w| {
        one(w, &first, &name).is_some_and(|p| {
            p.why
                .as_ref()
                .is_some_and(|y| y.contains("Another program"))
        })
    })
    .await;
    drop(mine);

    // Savrion crashes. Nothing of it stays behind, and nothing starts by itself.
    drop(engine);
    closes(b).await;
    let _engine = p.start("50");
    let mut w = p.window().await;
    let gone = one(&w, &second, &other.name).unwrap().clone();
    assert!(gone.state == ProgramState::Stopped && gone.command.is_some());
    sleep(Duration::from_secs(1)).await;
    assert!(visit(b, "").is_none());
    w.ask(Call::TaskProgramStart {
        task: second.clone(),
        program: gone.id.clone(),
    })
    .await
    .unwrap();
    running(&mut w, &second, b).await;
    w.ask(Call::TaskProgramForget {
        task: second.clone(),
        program: gone.id,
    })
    .await
    .unwrap();
    assert!(visit(b, "").is_none());
    w.until("off the list", |w| w.tasks[&second].programs.is_empty())
        .await;
}

#[tokio::test]
async fn it_ends_when_the_task_is_merged_put_away_moved_or_deleted() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let port = free();
    let task = start_in(
        &mut w,
        &project.id,
        "fix the total",
        Setting::OnItsOwn,
        WorksIn::Copy,
    )
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    more(&mut w, &task, &serve(port)).await;
    let program = running(&mut w, &task, port).await;
    let again = Call::TaskProgramStart {
        task: task.clone(),
        program: program.id.clone(),
    };

    // Put away, and in the archive.
    let until = Some(LaterUntil {
        until: Some("2199-01-01T00:00:00.000Z".into()),
        limit: None,
        ci: false,
    });
    w.ask(Call::TaskLater {
        task: task.clone(),
        later: until,
    })
    .await
    .unwrap();
    closes(port).await;
    w.ask(Call::TaskLater {
        task: task.clone(),
        later: None,
    })
    .await
    .unwrap();
    w.ask(again.clone()).await.unwrap();
    running(&mut w, &task, port).await;
    w.ask(Call::TaskArchive {
        task: task.clone(),
        archived: true,
    })
    .await
    .unwrap();
    closes(port).await;
    w.ask(Call::TaskArchive {
        task: task.clone(),
        archived: false,
    })
    .await
    .unwrap();

    // Deleted, and back.
    w.ask(again.clone()).await.unwrap();
    running(&mut w, &task, port).await;
    w.ask(Call::TaskDelete { task: task.clone() })
        .await
        .unwrap();
    closes(port).await;
    w.ask(Call::TaskBringBack { task: task.clone() })
        .await
        .unwrap();

    // Merged: it ends before Savrion looks at what is merged, and not when the user only asks for the changes.
    w.ask(again.clone()).await.unwrap();
    running(&mut w, &task, port).await;
    let Ok(Reply::Files { state, .. }) = w
        .ask(Call::TaskFiles {
            task: task.clone(),
            from: None,
        })
        .await
    else {
        panic!()
    };
    assert!(visit(port, "").is_some());
    w.ask(Call::TaskMerge {
        task: task.clone(),
        seen: state,
        message: None,
    })
    .await
    .unwrap();
    assert!(
        w.ask(again.clone()).await.is_err(),
        "it starts during the merge"
    );
    closes(port).await;
    w.state(&task, TaskState::Merged).await;

    // To another folder: what is there is something else, so it isn't offered anymore.
    let port = free();
    let moves = start_in(
        &mut w,
        &project.id,
        &serve(port),
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&moves, TaskState::Answered).await;
    running(&mut w, &moves, port).await;
    place(&mut w, &moves, &project.id, WorksIn::Copy, true)
        .await
        .unwrap();
    closes(port).await;
    w.until("no programs", |w| w.tasks[&moves].programs.is_empty())
        .await;
}

/// The project goes off the list, and its tasks with it. Then nobody could stop it anymore.
#[tokio::test]
async fn it_ends_when_the_project_goes_off_the_list() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let port = free();
    let task = start_in(
        &mut w,
        &project.id,
        &serve(port),
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&task, TaskState::Answered).await;
    running(&mut w, &task, port).await;
    let gone = Call::ProjectRemove {
        project: project.id.clone(),
    };
    w.ask(gone).await.unwrap();
    closes(port).await;
    w.until("no task", |w| !w.tasks.contains_key(&task)).await;
    sleep(Duration::from_millis(500)).await;
    w.ask(Call::ResourcesRead {}).await.unwrap();
    assert!(!w.tasks.contains_key(&task), "it came back");
    // It's there again with the project, and can start.
    w.add_project(&p.project()).await;
    w.until("the task", |w| w.tasks.contains_key(&task)).await;
    let program = w.tasks[&task].programs[0].clone();
    assert_eq!(program.state, ProgramState::Stopped);
    let start = Call::TaskProgramStart {
        task: task.clone(),
        program: program.id,
    };
    w.ask(start).await.unwrap();
    running(&mut w, &task, port).await;
}

/// What it writes after its turn is of nobody in the user's folder, and Undo of the task leaves it alone.
#[tokio::test]
async fn what_it_writes_after_the_turn_hurts_no_count_and_no_undo() {
    let p = Place::new();
    with_server(&p);
    let top = p.project();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&top).await;
    let port = free();
    let task = start_in(
        &mut w,
        &project.id,
        "fix the total",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&task, TaskState::Done).await;
    let fixed = read(&top, "src/cart.js");
    let before = files(&mut w, &task).await;
    more(&mut w, &task, &serve(port)).await;
    running(&mut w, &task, port).await;
    visit(port, "write");
    visit(port, "hold");
    assert!(
        read(&top, "visits.txt").contains("a visit")
            && std::fs::read(top.join("held.txt")).is_err()
    );
    assert_eq!(files(&mut w, &task).await, before);
    assert_eq!(w.tasks[&task].lines.files as usize, before.len());
    // Another turn with an edit: only that counts, also with a file that nobody else can open.
    more(&mut w, &task, "append notes.js").await;
    let after = files(&mut w, &task).await;
    assert!(
        after.contains(&"notes.js".into()) && !after.contains(&"visits.txt".into()),
        "{after:?}"
    );
    visit(port, "write");
    let undone = undo(&mut w, &task, None, None, false).await;
    assert!(
        !undone
            .back
            .iter()
            .any(|f| f == "visits.txt" || f == "held.txt"),
        "{undone:?}"
    );
    assert!(undone.back.iter().any(|f| f == "src/cart.js"), "{undone:?}");
    assert_ne!(read(&top, "src/cart.js"), fixed);
    assert_eq!(read(&top, "visits.txt").lines().count(), 2);
    // It only stood still for a moment.
    assert_eq!(visit(port, "").as_deref(), Some("play"));
}

/// In a copy everything counts, so also what the program wrote. And Undo puts that back, while it goes on.
#[tokio::test]
async fn in_a_copy_it_counts_and_undo_works_while_it_goes_on() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let port = free();
    let task = start_in(
        &mut w,
        &project.id,
        "fix the total",
        Setting::OnItsOwn,
        WorksIn::Copy,
    )
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    more(&mut w, &task, &serve(port)).await;
    running(&mut w, &task, port).await;
    visit(port, "write");
    more(&mut w, &task, "append notes.js").await;
    let all = files(&mut w, &task).await;
    assert!(
        all.contains(&"visits.txt".into()) && all.contains(&"src/cart.js".into()),
        "{all:?}"
    );
    undo(&mut w, &task, None, None, false).await;
    let all = files(&mut w, &task).await;
    assert!(
        !all.contains(&"src/cart.js".into()) && !all.contains(&"visits.txt".into()),
        "{all:?}"
    );
    assert_eq!(visit(port, "").as_deref(), Some("play"));
}

/// Git can't read a file that a program keeps to itself. The turn is still a good one, and it's said plainly.
#[tokio::test]
async fn a_file_that_it_keeps_to_itself_fails_no_turn() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let port = free();
    let task = start_in(
        &mut w,
        &project.id,
        "fix the total",
        Setting::OnItsOwn,
        WorksIn::Copy,
    )
    .await;
    w.allow_all(&task, TaskState::Ready).await;
    let lines = w.tasks[&task].lines;
    more(
        &mut w,
        &task,
        &serve(port).replace("'; Start", "','hold'; Start"),
    )
    .await;
    let program = running(&mut w, &task, port).await;
    w.state(&task, TaskState::Ready).await;
    assert_eq!(w.tasks[&task].lines, lines);
    let said = |e: &Event| matches!(&e.body, Body::Note { text } if text.contains("held.txt is open in another program"));
    assert!(w.chat(&task).await.iter().any(said));
    let all = Call::TaskUndo {
        task: task.clone(),
        from: None,
        files: None,
        look: false,
    };
    assert_eq!(w.ask(all).await.unwrap_err().kind, ProblemKind::FolderBusy);
    w.ask(Call::TaskProgramStop {
        task: task.clone(),
        program: program.id,
    })
    .await
    .unwrap();
    undo(&mut w, &task, None, None, false).await;
    assert!(files(&mut w, &task).await.is_empty());
}

#[tokio::test]
async fn a_link_that_leads_nowhere_is_said() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let port = free();
    let text = format!("serve: 'nothing' || The game runs at http://localhost:{port}/.");
    let task = start_in(
        &mut w,
        &project.id,
        &text,
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&task, TaskState::Answered).await;
    w.until("the dead link", |w| !w.tasks[&task].programs.is_empty())
        .await;
    let dead = w.tasks[&task].programs[0].clone();
    assert!(
        dead.state == ProgramState::Stopped
            && dead.command.is_none()
            && dead.name == format!("localhost:{port}")
    );
    let start = Call::TaskProgramStart {
        task: task.clone(),
        program: dead.id,
    };
    assert!(
        w.ask(start)
            .await
            .unwrap_err()
            .text
            .contains("Ask the agent")
    );
    // The next answer is about something else.
    more(&mut w, &task, "run: npm test").await;
    w.until("it's gone", |w| w.tasks[&task].programs.is_empty())
        .await;
    // One that the user runs is there, so there is nothing to say.
    let mine = TcpListener::bind("127.0.0.1:0").unwrap();
    let text = format!(
        "serve: 'nothing' || See http://localhost:{}/.",
        mine.local_addr().unwrap().port()
    );
    more(&mut w, &task, &text).await;
    assert!(w.tasks[&task].programs.is_empty());
}

/// Nobody is above it anymore, and it has the rights of the user. Still it can't talk to the engine.
#[tokio::test]
async fn what_goes_on_is_not_let_in() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let port = free();
    let address = std::fs::read_to_string(crate::place::address(&p.data())).unwrap();
    let pipe = address
        .lines()
        .next()
        .unwrap()
        .rsplit('\\')
        .next()
        .unwrap()
        .to_string();
    let text = serve(port).replace("serve: ", &format!("serve: $env:THE_PIPE = '{pipe}'; "));
    let task = start_in(
        &mut w,
        &project.id,
        &text,
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.allow_all(&task, TaskState::Answered).await;
    let program = running(&mut w, &task, port).await;
    // -1: the connection is closed at once.
    let tries = |port| tokio::task::spawn_blocking(move || visit(port, "pipe"));
    assert_eq!(tries(port).await.unwrap().as_deref(), Some("read -1"));
    // Also when the user started it again, with what its command had set.
    w.ask(Call::TaskProgramStop {
        task: task.clone(),
        program: program.id.clone(),
    })
    .await
    .unwrap();
    w.ask(Call::TaskProgramStart {
        task: task.clone(),
        program: program.id,
    })
    .await
    .unwrap();
    w.until("it starts", |w| {
        w.tasks[&task].programs[0].state != ProgramState::Stopped
    })
    .await;
    running(&mut w, &task, port).await;
    assert_eq!(tries(port).await.unwrap().as_deref(), Some("read -1"));
}

/// Going back in the chat takes the files along, and leaves what runs alone.
#[tokio::test]
async fn a_program_goes_on_when_the_chat_goes_back() {
    let p = Place::new();
    with_server(&p);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = start_in(
        &mut w,
        &project.id,
        "fix it",
        Setting::OnItsOwn,
        WorksIn::Folder,
    )
    .await;
    w.state(&task, TaskState::Done).await;
    let port = free();
    more(&mut w, &task, &serve(port)).await;
    running(&mut w, &task, port).await;
    more(&mut w, &task, "append a.js").await;
    let t = crate::back::back(&mut w, &task, "append a.js", true).await;
    assert!(!p.project().join("a.js").exists());
    assert_eq!(
        (visit(port, "").as_deref(), t.kept.len()),
        (Some("play"), 1)
    );
    running(&mut w, &task, port).await;
}
