//! Full access while nobody is there: nothing waits for an answer, and what a command deletes is moved to a safe place first.

use crate::window::*;
use protocol::*;
use std::path::Path;
use std::time::Duration;
use tokio::time::sleep;

fn away(p: &Place, ms: &str) -> Engine {
    Engine(
        p.command("50", &["--fake"])
            .env("SAVRION_FAKE_AWAY", ms)
            .spawn()
            .unwrap(),
    )
}

fn rescued(w: &Window) -> Vec<(Vec<String>, Vec<LeftAlone>)> {
    let one = |e: &Event| match &e.body {
        Body::StepRescued { went, left, .. } => Some((went.clone(), left.clone())),
        _ => None,
    };
    w.events.iter().filter_map(one).collect()
}

/// The test agent only says that it runs something. So what is gone afterwards was moved by Savrion.
pub async fn run(w: &mut Window, task: &Id, command: &str) {
    let ends = |w: &Window| {
        w.events
            .iter()
            .filter(|e| matches!(e.body, Body::TurnDone { .. }))
            .count()
    };
    let before = ends(w);
    w.ask(send_call(task, &format!("run: {command}"), When::Now))
        .await
        .unwrap();
    w.until("the end of the turn", |w| {
        ends(w) > before || w.task(task).question.is_some()
    })
    .await;
    assert!(w.task(task).question.is_none(), "{command} asked");
}

pub async fn held(w: &mut Window) -> Vec<Held> {
    match w.ask(Call::HeldRead {}).await {
        Ok(Reply::Held { held }) => held,
        other => panic!("{other:?}"),
    }
}

fn large(file: &Path, size: u64) {
    std::fs::write(file, "film").unwrap();
    #[cfg(windows)]
    assert!(
        crate::hidden::command("fsutil")
            .args(["sparse", "setflag"])
            .arg(file)
            .output()
            .unwrap()
            .status
            .success()
    );
    std::fs::OpenOptions::new()
        .write(true)
        .open(file)
        .unwrap()
        .set_len(size)
        .unwrap();
}

/// Films that Git leaves out, in the user's own folder.
pub async fn films(w: &mut Window, p: &Place, setting: Setting) -> Id {
    let top = p.project();
    std::fs::write(top.join(".gitignore"), "raw/\nnode_modules/\n").unwrap();
    std::fs::create_dir_all(top.join("raw")).unwrap();
    // Small ones are in our own store, so Undo brings those back.
    for name in ["my first.mov", "b.mov", "c.mov", "e.mov"] {
        large(&top.join("raw").join(name), 20 * 1000 * 1000);
    }
    std::fs::write(top.join("raw").join("notes.txt"), "notes").unwrap();
    std::fs::create_dir_all(top.join("node_modules/a")).unwrap();
    std::fs::write(top.join("node_modules/a/index.js"), "").unwrap();
    let project = w.add_project(&top).await;
    let mut call = start_call(&project, "fix it", setting);
    if let Call::TaskStart { works, .. } = &mut call {
        *works = Some(WorksIn::Folder);
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    w.state(&task.id, TaskState::Done).await;
    task.id
}

#[tokio::test]
async fn what_nobody_could_bring_back_is_moved_away_before_a_command_deletes_it() {
    for setting in [Setting::OnItsOwn, Setting::Automatic] {
        let p = Place::new();
        let _engine = p.start("50");
        let mut w = p.window().await;
        let task = films(&mut w, &p, setting).await;
        let raw = p.project().join("raw");
        // In the middle of a chain, with quotes.
        run(
            &mut w,
            &task,
            "npm test && rm \"raw/my first.mov\" && npm test",
        )
        .await;
        assert_eq!(
            rescued(&w),
            [(vec!["raw/my first.mov".to_string()], vec![])],
            "{setting:?}"
        );
        assert!(!raw.join("my first.mov").exists() && raw.join("b.mov").exists());
        // With a star: only the films.
        run(&mut w, &task, "rm raw/*.mov").await;
        let (mut went, left) = rescued(&w).pop().unwrap();
        went.sort();
        assert_eq!(
            (went, left.len()),
            (
                vec!["raw/b.mov".into(), "raw/c.mov".into(), "raw/e.mov".into()],
                0
            )
        );
        assert!(raw.join("notes.txt").exists());
        // What comes back by itself, and what Git has, doesn't go through this.
        let before = rescued(&w).len();
        run(&mut w, &task, "rm -rf node_modules").await;
        run(&mut w, &task, "rm package.json").await;
        assert_eq!(rescued(&w).len(), before);
        // Back, each by itself, and never over something that has the name now.
        let all = held(&mut w).await;
        assert_eq!(all.len(), 4);
        std::fs::write(raw.join("b.mov"), "new").unwrap();
        for h in all {
            let back = w
                .ask(Call::HeldBack {
                    id: h.id,
                    name: None,
                })
                .await;
            assert_eq!(back.is_err(), h.path.ends_with("b.mov"), "{}", h.path);
        }
        assert_eq!(
            std::fs::metadata(raw.join("my first.mov")).unwrap().len(),
            20 * 1000 * 1000
        );
        assert_eq!(std::fs::read_to_string(raw.join("b.mov")).unwrap(), "new");
    }
}

/// `git clean` with the files that Git leaves out.
#[tokio::test]
async fn a_clean_of_git_takes_nothing_for_good() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    run(&mut w, &task, "git clean -xqfd").await;
    let raw = p.project().join("raw");
    assert!(!raw.join("b.mov").exists(), "{:?}", rescued(&w));
    assert!(p.project().join("node_modules/a/index.js").exists());
    for h in held(&mut w).await {
        w.ask(Call::HeldBack {
            id: h.id,
            name: None,
        })
        .await
        .unwrap();
    }
    assert!(raw.join("b.mov").exists());
}

/// 30 GB is a rename, so it takes no time and no room.
#[cfg(windows)]
#[tokio::test]
async fn a_very_large_film_is_moved_at_once() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    let film = p.project().join("raw").join("b.mov");
    large(&film, 30 * 1024 * 1024 * 1024);
    let began = std::time::Instant::now();
    run(&mut w, &task, "rm raw/b.mov").await;
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "{:?}",
        began.elapsed()
    );
    assert!(!film.exists());
    let all = held(&mut w).await;
    assert_eq!((all.len(), all[0].bytes), (1, 30 * 1024 * 1024 * 1024));
    w.ask(Call::HeldBack {
        id: all[0].id.clone(),
        name: None,
    })
    .await
    .unwrap();
    assert_eq!(
        std::fs::metadata(&film).unwrap().len(),
        30 * 1024 * 1024 * 1024
    );
}

/// The link goes, and what it points to stays where it is.
#[cfg(windows)]
#[tokio::test]
async fn a_link_is_never_followed() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    let other = p.data().with_file_name("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("mine.txt"), "mine").unwrap();
    let link = p.project().join("raw").join("link");
    let made = crate::hidden::command("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(&other)
        .output()
        .unwrap();
    assert!(made.status.success());
    run(&mut w, &task, "rm -rf raw/link").await;
    run(&mut w, &task, "rm -rf raw").await;
    assert_eq!(
        std::fs::read_to_string(other.join("mine.txt")).unwrap(),
        "mine"
    );
}

/// What the agent heard about its last command, when that didn't run.
fn refused(w: &Window) -> Option<String> {
    w.events.iter().rev().find_map(|e| match &e.body {
        Body::StepDone { ok, output, .. } => Some((!ok).then(|| output.clone()).flatten()),
        _ => None,
    })?
}

/// With a slash at the end the command empties the folder behind the link.
#[cfg(windows)]
#[tokio::test]
async fn what_is_behind_a_link_goes_to_the_safe_place() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    let other = p.data().with_file_name("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("mine.txt"), "mine").unwrap();
    let link = p.project().join("link");
    let made = crate::hidden::command("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(&other)
        .output()
        .unwrap();
    assert!(made.status.success());
    run(&mut w, &task, "rm -rf link/").await;
    assert!(other.exists() && !other.join("mine.txt").exists());
    let (went, left) = rescued(&w).pop().unwrap();
    assert!(
        went[0].ends_with("other/mine.txt") && left.is_empty(),
        "{went:?}"
    );
}

/// The command itself refuses a folder then, so nothing may go.
#[tokio::test]
async fn a_folder_stays_when_the_command_wouldnt_take_it() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    for command in ["rm raw", "rm -f raw/", "rm raw nothing"] {
        run(&mut w, &task, command).await;
        assert!(p.project().join("raw/b.mov").exists(), "{command}");
    }
    assert!(rescued(&w).is_empty());
    run(&mut w, &task, "rm -r raw").await;
    assert!(!p.project().join("raw").exists());
}

/// Full access doesn't stand in the way of ordinary work: nothing is refused and nothing is moved.
#[tokio::test]
async fn ordinary_work_just_goes() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    for command in [
        "rm -rf node_modules dist",
        "npm run build && rm -rf node_modules dist; echo \"$?\"",
        "if [ -d node_modules ]; then rm -rf node_modules; fi && npm ci",
        "for d in node_modules dist; do rm -rf \"$d\"; done",
        "find . -name '*.log' -not -path './node_modules/*' -delete",
        "rm -rf node_modules/$NAME",
        "cat raw/notes.txt; rm raw/notes.txt",
        "node -e \"console.log(`date`, $(($RANDOM % 3)))\"",
    ] {
        run(&mut w, &task, command).await;
        assert_eq!(refused(&w), None, "{command}");
    }
    assert!(rescued(&w).is_empty(), "{:?}", rescued(&w));
}

/// When nobody can see which files it's about, the agent hears how to write it. Nobody is asked, and the task goes on.
#[tokio::test]
async fn a_delete_that_cant_be_read_is_written_again() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    for (command, why) in [
        ("rm raw/$NAME", "raw/$NAME: it doesn't say which files"),
        (
            "for f in $(cat list.txt); do rm \"$f\"; done",
            "$f: it doesn't say which files",
        ),
        (
            "ffmpeg -i raw/b.mov b.mp4 && rm raw/b.mov",
            "raw/b.mov: something before it",
        ),
    ] {
        run(&mut w, &task, command).await;
        let says = refused(&w).unwrap_or_default();
        assert!(says.contains(why), "{command}: {says}");
    }
    assert!(rescued(&w).is_empty() && p.project().join("raw/b.mov").exists());
    // As it's asked to.
    run(&mut w, &task, "rm raw/b.mov").await;
    assert_eq!(refused(&w), None);
    assert!(!p.project().join("raw/b.mov").exists());
}

/// Open in another program: then it isn't deleted, the command doesn't run, and the task goes on.
#[cfg(windows)]
#[tokio::test]
async fn what_cant_be_moved_is_left_for_you() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = films(&mut w, &p, Setting::OnItsOwn).await;
    let film = p.project().join("raw").join("b.mov");
    let open = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&film)
        .unwrap();
    run(&mut w, &task, "rm raw/b.mov && npm test").await;
    let (went, left) = rescued(&w).pop().unwrap();
    assert!(went.is_empty());
    assert_eq!(
        left.iter().map(|l| l.path.as_str()).collect::<Vec<_>>(),
        ["raw/b.mov"]
    );
    let ran = |e: &Event| matches!(&e.body, Body::StepDone { step, ok: true, .. } if step.title.starts_with("rm raw/b.mov"));
    assert!(!w.events.iter().any(ran));
    drop(open);
    assert!(film.exists());
}

fn by_away(w: &Window) -> usize {
    w.events
        .iter()
        .filter(|e| matches!(&e.body, Body::Answered { by, .. } if by == "away"))
        .count()
}

/// The user leaves, and comes back to finished work.
#[tokio::test]
async fn a_question_in_full_access_answers_itself() {
    let p = Place::new();
    let _engine = away(&p, "300");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w
        .start_task(&project, "ask me a question", Setting::OnItsOwn)
        .await;
    w.until("the end without an answer", |w| {
        w.tasks
            .get(&task)
            .is_some_and(|t| t.state == TaskState::Ready || t.state == TaskState::Answered)
    })
    .await;
    assert!(by_away(&w) > 0);
    assert!(
        w.events
            .iter()
            .any(|e| matches!(&e.body, Body::Waits { until: Some(_), .. }))
    );
}

#[tokio::test]
async fn a_question_waits_for_someone_who_is_there() {
    let p = Place::new();
    let _engine = away(&p, "1500");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let open = |w: &Window, t: &Id| w.tasks.get(t).and_then(|t| t.question.clone());
    // Only Full access goes on by itself.
    let task = w
        .start_task(&project, "ask me a question", Setting::Automatic)
        .await;
    w.until("a question", |w| open(w, &task).is_some()).await;
    let asks = open(&w, &task).unwrap().id;
    // The user clicked in it.
    let full = w
        .start_task(&project, "ask me a question", Setting::OnItsOwn)
        .await;
    w.until("a question", |w| open(w, &full).is_some()).await;
    let mine = open(&w, &full).unwrap().id;
    w.ask(Call::QuestionWait {
        task: full.clone(),
        question: mine.clone(),
    })
    .await
    .unwrap();
    sleep(Duration::from_secs(3)).await;
    w.seen(&task).await;
    assert_eq!(
        (open(&w, &task).unwrap().id, open(&w, &full).unwrap().id),
        (asks, mine)
    );
    assert_eq!(by_away(&w), 0);
    // And with the setting off none does, also after a restart.
    w.ask(Call::AwaySet { waits: true }).await.unwrap();
    assert!(matches!(
        w.ask(Call::AwayRead {}).await,
        Ok(Reply::Away { waits: true })
    ));
    let third = w
        .start_task(&project, "ask me a question", Setting::OnItsOwn)
        .await;
    w.until("a question", |w| open(w, &third).is_some()).await;
    sleep(Duration::from_secs(3)).await;
    assert!(w.ask(Call::AwayRead {}).await.is_ok());
    assert_eq!(by_away(&w), 0);
}
