//! Whole runs with small real projects, without the internet. No agent starts: its place is taken by the test.

use super::*;
use crate::hidden;
use crate::hub::Window;
use std::fs;

struct World {
    _tmp: tempfile::TempDir,
    user: PathBuf,
    data: PathBuf,
    e: Arc<Engine>,
    window: Arc<Window>,
}

fn git(top: &Path, args: &[&str]) -> String {
    let out = hidden::command("git")
        .current_dir(top)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().into()
}

fn write(top: &Path, name: &str, text: &str) {
    let path = top.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl World {
    /// A repository with these files, and a window that looks.
    fn new(files: &[(&str, &str)]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let (user, data) = (tmp.path().join("shop"), tmp.path().join("data"));
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&data).unwrap();
        write(
            &user,
            ".gitignore",
            ".env\nnode_modules\n*.json.local\nout.txt\n",
        );
        files.iter().for_each(|(n, t)| write(&user, n, t));
        git(&user, &["init", "-q", "-b", "main"]);
        git(&user, &["config", "user.name", "T"]);
        git(&user, &["config", "user.email", "t@example.com"]);
        git(&user, &["add", "-A"]);
        git(&user, &["commit", "-qm", "Start"]);
        let e = Engine::open(&data, true).unwrap();
        let window: Arc<Window> = Arc::default();
        e.hub.add_window(&window);
        let project = Project {
            id: "p".into(),
            name: "shop".into(),
            folder: user.to_string_lossy().into_owned(),
            base: Some("main".into()),
            tasks: 0,
            used: time::now(),
            works: None,
        };
        e.store.put_project(&project).unwrap();
        e.hub.change(Change::Project { project });
        Self {
            _tmp: tmp,
            user,
            data,
            e,
            window,
        }
    }

    /// The user said yes to this before.
    fn yes(&self, files: &[&str], steps: &[&str]) {
        let saved = setup::allow(&self.user, &self.user, &list(files, steps)).unwrap();
        setup::save(&self.data, &"p".to_string(), &saved).unwrap();
    }

    /// A new task with its copy.
    fn task(&self, id: &str) -> Worker {
        let project = self.e.hub.project("p").unwrap();
        let task: Task = serde_json::from_value(serde_json::json!({
            "id": id, "project": "p", "chat": format!("chat{id}"), "title": "T", "agent": "fake", "model": null,
            "effort": null, "setting": "ask_me", "state": "starting", "since": "2026-12-14T13:19:08Z",
            "created": "2026-12-14T13:19:08Z", "now": null, "lines": {"files":0,"added":0,"removed":0}, "seq": 0,
            "queue": [], "question": null, "problem": null, "merge": null, "context": null, "deleted": null,
        }))
        .unwrap();
        let copy = self.e.git.copy(&project, &task.id).unwrap();
        let extra = Extra {
            copy: copy.folder,
            start: copy.start,
            ..Extra::default()
        };
        let task = Task {
            setup: Some(SetupNow::default()),
            ..task
        };
        self.e.store.put_task(&task, &extra).unwrap();
        self.e.hub.change(Change::Task { task: task.clone() });
        let mut w = Worker::new(self.e.clone(), task, extra);
        w.copied = Some(1);
        w
    }
}

fn list(files: &[&str], steps: &[&str]) -> SetupList {
    let all = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    SetupList {
        files: all(files),
        steps: all(steps),
    }
}

/// Until it's over, or until it asks.
async fn run(w: &mut Worker) {
    assert!(w.setup_first());
    finish(w).await;
}

async fn finish(w: &mut Worker) {
    let began = Instant::now();
    while w.getter.is_some() {
        let said = tokio::time::timeout(Duration::from_secs(120), hear(&mut w.getter)).await;
        w.setup_said(said.expect("it takes too long"));
        assert!(began.elapsed() < Duration::from_secs(120));
    }
}

/// What the chat says about each step: what, how it ended, its title and its note.
fn rows(w: &Worker) -> Vec<(SetupWhat, SetupEnd, String, Option<String>)> {
    let (events, _) = w.e.store.read(&w.task.chat, None, 1000).unwrap();
    let row = |e: Event| match e.body {
        Body::SetupDone {
            step,
            what,
            end,
            note,
            ..
        } => Some((what, end, step.title, note)),
        _ => None,
    };
    events.into_iter().filter_map(row).collect()
}

fn whole_chat(w: &Worker) -> String {
    serde_json::to_string(&w.e.store.read(&w.task.chat, None, 1000).unwrap().0).unwrap()
}

fn given(answer: &str) -> Vec<Given> {
    vec![Given {
        answers: vec![answer.into()],
        text: None,
    }]
}

fn ask(w: &Worker) -> SetupAsk {
    w.task.setup.clone().unwrap().ask.expect("it doesn't ask")
}

const NEEDS: &str =
    r#"{"name":"shop","version":"1.0.0","dependencies":{"part":"file:part-1.0.0.tgz"}}"#;

#[tokio::test(flavor = "multi_thread")]
async fn nothing_runs_and_nothing_is_copied_before_the_user_says_yes() {
    let world = World::new(&[("package.json", NEEDS), ("package-lock.json", "{}")]);
    write(
        &world.user,
        ".env",
        "API_KEY=sk_live_REVIEW0001\nPORT=3000\n",
    );
    let mut w = world.task("a");
    run(&mut w).await;
    let a = ask(&w);
    assert_eq!(a.list, list(&[".env"], &["npm ci"]));
    assert_eq!(w.task.state, TaskState::Question);
    assert_eq!(w.task.question.as_ref().unwrap().id, a.question);
    let line = w.questions[0].parts[0].line.clone().unwrap();
    assert!(
        line.contains("npm ci") && line.contains(".env") && line.contains("agent can read"),
        "{line}"
    );
    assert!(!w.extra.copy.join(".env").exists() && !w.extra.copy.join("node_modules").exists());
    assert!(w.setup_first(), "the agent waits for the answer");
    assert!(w.run_setup().is_err() && w.refuse_move(AgentKind::Claude).is_some());
    // A made-up answer isn't one.
    assert!(w.answer(a.question.clone(), given("start")).is_err());
    assert_eq!(setup::saved(&world.data, &"p".to_string()), None);

    // Without it, once.
    w.answer(a.question, given("skip")).unwrap();
    assert!(w.getter.is_none() && !w.setup_first());
    assert!(!w.extra.copy.join(".env").exists());
    // Not answered by a Stop, so it asks again.
    let mut w = world.task("b");
    run(&mut w).await;
    w.stop();
    assert_eq!(
        (w.task.state, &w.task.setup.as_ref().unwrap().ask),
        (TaskState::Stopped, &None)
    );
    run(&mut w).await;
    // Never for this project.
    w.answer(ask(&w).question, given("never")).unwrap();
    let mut w = world.task("c");
    run(&mut w).await;
    assert!(w.task.setup.as_ref().unwrap().over && rows(&w).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_come_along_and_never_leave_the_copy() {
    let world = World::new(&[("a.txt", "1")]);
    write(
        &world.user,
        ".env",
        "API_KEY=sk_live_REVIEW0001\nPORT=3000\n",
    );
    write(
        &world.user,
        "key.json.local",
        "{\"secret\":\"hunter-REVIEW0002\"}",
    );
    let show = if cfg!(windows) {
        "type .env key.json.local"
    } else {
        "cat .env key.json.local"
    };
    world.yes(
        &[".env", "key.json.local", "gone.json.local"],
        &[show, "exit 4"],
    );
    let mut w = world.task("a");
    run(&mut w).await;
    let copy = w.extra.copy.clone();
    assert_eq!(
        fs::read(copy.join(".env")).unwrap(),
        fs::read(world.user.join(".env")).unwrap()
    );
    let rows = rows(&w);
    assert_eq!((rows[0].0, rows[0].2.as_str()), (SetupWhat::Code, "main"));
    assert_eq!((rows[1].0, rows[1].1), (SetupWhat::Files, SetupEnd::Failed));
    assert_eq!(
        rows[1].3.as_deref(),
        Some("gone.json.local isn't in your folder anymore.")
    );
    assert_eq!((rows[2].1, rows[3].1), (SetupEnd::Done, SetupEnd::Failed));
    let chat = whole_chat(&w);
    assert!(
        !chat.contains("REVIEW000") && chat.contains("[hidden: API_KEY]"),
        "{chat}"
    );

    // The agent hears it once, without a value, and before the words of the user.
    let told = w.with_setup("Fix it".into());
    assert!(
        told.ends_with("The user's message:\n\nFix it") && told.contains("failed with exit code 4"),
        "{told}"
    );
    // One file is gone, but the others are there and their values stay secret.
    assert!(told.contains("gone.json.local isn't in your folder"));
    assert!(told.contains("never print") && !told.contains("REVIEW000"));
    assert_eq!(w.with_setup("More".into()), "More");

    // The agent takes the rules of Git away and changes a file. No value gets into a snapshot or the project.
    fs::write(copy.join(".gitignore"), "").unwrap();
    fs::write(copy.join("a.txt"), "2").unwrap();
    let snapshot = world.e.git.snapshot(&w.task.id).unwrap();
    let (files, seen) = world.e.git.files(&w.task.id, &w.extra.start).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, [".gitignore", "a.txt"]);
    let project = world.e.hub.project("p").unwrap();
    world
        .e
        .git
        .merge(&project, &w.task.id, &w.extra.start, &seen, "work")
        .unwrap();
    assert_eq!(git(&world.user, &["ls-files"]), ".gitignore\na.txt");
    assert!(!snapshot.is_empty());
    let kept = world.e.git.kept_out(&w.task.id).unwrap();
    assert!(files::keeps_keys(&copy, "./KEY.json.local", &kept).is_err() || !cfg!(windows));
    assert!(files::keeps_keys(&copy, "a.txt", &kept).is_ok());
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_link_never_brings_a_file_from_elsewhere_or_puts_one_there() {
    let world = World::new(&[("a.txt", "1")]);
    let away = world.data.parent().unwrap().join("away");
    write(&away, "x.json.local", "of someone else");
    write(&world.user, "in/x.json.local", "1");
    world.yes(&["in/x.json.local"], &[]);
    fs::remove_dir_all(world.user.join("in")).unwrap();
    assert!(setup::tests::junction(&world.user.join("in"), &away));
    let mut w = world.task("a");
    run(&mut w).await;
    assert_eq!(
        rows(&w)[1].3.as_deref(),
        Some("in/x.json.local leads out of the project, so it stays there.")
    );
    assert!(!w.extra.copy.join("in").exists());

    // The other way around: the copy has a link out of it, such as one the code of somebody else made.
    fs::remove_dir(world.user.join("in")).unwrap();
    write(&world.user, "in/x.json.local", "mine");
    let mut w = world.task("b");
    assert!(setup::tests::junction(&w.extra.copy.join("in"), &away));
    run(&mut w).await;
    assert_eq!(rows(&w)[1].1, SetupEnd::Failed);
    assert_eq!(
        fs::read_to_string(away.join("x.json.local")).unwrap(),
        "of someone else"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_step_stops_nothing_and_can_be_tried_again() {
    let world = World::new(&[("a.txt", "1")]);
    let twice = if cfg!(windows) {
        "if exist again (echo fine) else (echo x> again & echo no such database & exit /b 3)"
    } else {
        "if [ -f again ]; then echo fine; else echo x > again; echo no such database; exit 3; fi"
    };
    world.yes(&[], &[twice, "echo after> out.txt"]);
    let mut w = world.task("a");
    run(&mut w).await;
    let ends = |w: &Worker| rows(w).iter().skip(1).map(|r| r.1).collect::<Vec<_>>();
    assert_eq!(ends(&w), [SetupEnd::Failed, SetupEnd::Done]);
    assert!(w.extra.copy.join("out.txt").is_file());
    let now = w.task.setup.clone().unwrap();
    assert!(now.over && !now.running && now.done == ["echo after> out.txt"]);
    assert!(!w.setup_first(), "the agent starts");

    // While the agent works it waits, and that can be taken back.
    w.extra.turn = 1;
    w.turn = true;
    w.task.state = TaskState::Working;
    w.run_setup().unwrap();
    assert!(w.task.setup.as_ref().unwrap().waits && w.getter.is_none() && !w.setup_first());
    assert!(w.e.hub.working().is_some());
    w.stop_setup(None).unwrap();
    assert!(!w.task.setup.as_ref().unwrap().waits);
    w.run_setup().unwrap();
    w.turn = false;
    w.task.state = TaskState::Ready;
    assert!(w.setup_first());
    assert!(w.run_checks().is_err() && w.run_setup().is_err());
    finish(&mut w).await;
    assert_eq!(
        ends(&w),
        [SetupEnd::Failed, SetupEnd::Done, SetupEnd::Done],
        "only what was left ran"
    );
    assert!(w.with_setup("Go".into()).contains("worked"));
    assert!(w.run_setup().is_err(), "nothing is left");
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_one_step_and_a_stopped_task_all_of_them() {
    let world = World::new(&[("a.txt", "1")]);
    let long = if cfg!(windows) {
        "ping -n 60 127.0.0.1 >nul"
    } else {
        "exec sleep 60"
    };
    world.yes(&[], &[long, "echo after> out.txt"]);
    let mut w = world.task("a");
    assert!(w.setup_first());
    let at = |w: &Worker| w.getter.as_ref()?.at.as_ref().map(|(_, s)| s.id.clone());
    while at(&w).is_none() {
        let said = hear(&mut w.getter).await;
        w.setup_said(said);
    }
    let first = at(&w);
    let began = Instant::now();
    w.stop_setup(first.clone()).unwrap();
    while at(&w) == first {
        let said = hear(&mut w.getter).await;
        w.setup_said(said);
    }
    // The second click of a fast one is about a step that's over.
    w.stop_setup(first).unwrap();
    finish(&mut w).await;
    let ends: Vec<SetupEnd> = rows(&w).iter().skip(1).map(|r| r.1).collect();
    assert_eq!(ends, [SetupEnd::Stopped, SetupEnd::Done]);
    assert!(began.elapsed() < Duration::from_secs(20));

    let mut w = world.task("b");
    assert!(w.setup_first());
    while at(&w).is_none() {
        let said = hear(&mut w.getter).await;
        w.setup_said(said);
    }
    w.stop();
    assert!(w.getter.is_none() && w.task.state == TaskState::Stopped);
    assert!(
        !w.task.setup.as_ref().unwrap().over,
        "Continue goes on with it"
    );
    assert_eq!(rows(&w).last().unwrap().1, SetupEnd::Stopped);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_script_asks_again_and_a_stranger_always() {
    let (file, command, echo) = if cfg!(windows) {
        ("setup.cmd", "call .\\setup.cmd", "@echo")
    } else {
        ("setup.sh", "sh ./setup.sh", "echo")
    };
    let script = |word: &str| format!("{echo} {word}> out.txt\n");
    let world = World::new(&[(file, &script("one"))]);
    world.yes(&[], &[command]);
    write(&world.user, file, &script("two"));
    git(&world.user, &["commit", "-qam", "New setup"]);
    let mut w = world.task("a");
    run(&mut w).await;
    let a = ask(&w);
    assert_eq!(a.changed[0].scripts[0].text, script("two"));
    assert!(!w.extra.copy.join("out.txt").exists());
    w.answer(a.question, given("run")).unwrap();
    finish(&mut w).await;
    assert_eq!(
        fs::read_to_string(w.extra.copy.join("out.txt"))
            .unwrap()
            .trim(),
        "two"
    );
    let mut w = world.task("b");
    run(&mut w).await;
    assert_eq!(
        rows(&w)[1].1,
        SetupEnd::Done,
        "the yes was for every new task"
    );

    // Nobody is there to say yes to a new one.
    write(&world.user, file, &script("three"));
    git(&world.user, &["commit", "-qam", "Newer setup"]);
    world.e.hub.remove_window(&world.window);
    let mut w = world.task("c");
    run(&mut w).await;
    assert_eq!(rows(&w)[1].1, SetupEnd::Changed);
    assert!(whole_chat(&w).contains("three") && !w.extra.copy.join("out.txt").exists());
    // The click on Run it is that yes. The agent isn't working then.
    w.task.state = TaskState::Answered;
    w.run_setup().unwrap();
    finish(&mut w).await;
    assert!(w.extra.copy.join("out.txt").exists());
    world.e.hub.add_window(&world.window);

    // The same code, but a pull request of someone else.
    git(&world.user, &["revert", "--no-edit", "HEAD"]);
    let mut w = world.task("d");
    w.task.github = Some(TaskGitHub {
        repo: "a/b".into(),
        issue: None,
        pull: Some(12),
        url: None,
        branch: None,
        branch_repo: None,
        head: None,
        pushed: None,
        state: None,
        theirs: true,
        merged: false,
    });
    run(&mut w).await;
    let a = ask(&w);
    assert_eq!((a.pull, a.changed.len()), (Some(12), 0));
    assert!(w.answer(a.question.clone(), given("run")).is_err());
    w.answer(a.question, given("once")).unwrap();
    finish(&mut w).await;
    assert_eq!(rows(&w)[1].1, SetupEnd::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_window_the_task_goes_on_and_says_what_is_missing() {
    let world = World::new(&[("package.json", NEEDS), ("package-lock.json", "{}")]);
    world.e.hub.remove_window(&world.window);
    let mut w = world.task("a");
    run(&mut w).await;
    assert!(w.task.setup.as_ref().unwrap().over && w.questions.is_empty());
    assert!(whole_chat(&w).contains("haven't said yet"));
    assert!(rows(&w).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn one_answer_is_for_all_new_tasks_that_ask() {
    let world = World::new(&[("package.json", NEEDS), ("package-lock.json", "{}")]);
    let (mut a, mut b) = (world.task("a"), world.task("b"));
    run(&mut a).await;
    run(&mut b).await;
    a.answer(ask(&a).question, given("never")).unwrap();
    // What the engine sends to the worker of the other one.
    b.answer(ask(&b).question, given("saved")).unwrap();
    finish(&mut b).await;
    // Only the copy itself, which was there before the question.
    assert!(b.task.setup.as_ref().unwrap().over && rows(&b).len() == 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn packages_are_installed_and_then_kept_ready_for_the_next_task() {
    if setup::on_path("npm").is_none() {
        return eprintln!("no npm on this computer");
    }
    let world = World::new(&[("package.json", "{\"name\":\"shop\",\"version\":\"1.0.0\"}")]);
    // A package of our own with a script, made here, so nothing comes from the internet.
    write(
        &world.user,
        "part/package.json",
        "{\"name\":\"part\",\"version\":\"1.0.0\",\"main\":\"i.js\"}",
    );
    write(&world.user, "part/i.js", "module.exports = 42\n");
    let npm = |args: &str| {
        let mut c = if cfg!(windows) {
            let mut cmd = hidden::command("cmd");
            cmd.args(["/d", "/c", "npm"]);
            cmd
        } else {
            hidden::command("npm")
        };
        c.env("npm_config_cache", world.data.join("npm"))
            .env("npm_config_offline", "true");
        let out = c
            .current_dir(&world.user)
            .args(args.split(' '))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    npm("pack ./part");
    fs::remove_dir_all(world.user.join("part")).unwrap();
    write(&world.user, "package.json", NEEDS);
    npm("install");
    fs::remove_dir_all(world.user.join("node_modules")).unwrap();
    git(&world.user, &["add", "-A"]);
    git(&world.user, &["commit", "-qm", "A package"]);

    world.yes(&[], &["npm ci --offline"]);
    let mut w = world.task("a");
    run(&mut w).await;
    let last = rows(&w).pop().unwrap();
    assert_eq!(
        (last.0, last.1, last.3.as_deref()),
        (SetupWhat::Packages, SetupEnd::Done, Some("1 package"))
    );
    let file = "node_modules/part/i.js";
    assert_eq!(
        fs::read_to_string(w.extra.copy.join(file)).unwrap(),
        "module.exports = 42\n"
    );
    // This one needs a file of the project, so it isn't kept ready.
    assert_eq!(
        spare::key(&"p".to_string(), &w.extra.copy, "npm ci --offline"),
        None
    );

    // One without packages from files is. Husky's own script does nothing, so it's fine.
    setup::tests::npm_project(&world.user, "1.0.0");
    write(
        &world.user,
        "package.json",
        "{\"name\":\"shop\",\"version\":\"1.0.0\"}",
    );
    git(&world.user, &["commit", "-qam", "Another"]);
    world.yes(&[], &["npm ci --offline"]);
    let w = world.task("b");
    let key = spare::key(&"p".to_string(), &w.extra.copy, "npm ci --offline").unwrap();
    // As if the install made it: the test has no package from a registry.
    write(&world.data, "ready/x/node_modules/a/i.js", "1");
    write(
        &world.data,
        "ready/x/made.json",
        &serde_json::to_string(&key).unwrap(),
    );
    let mut w = w;
    run(&mut w).await;
    let last = rows(&w).pop().unwrap();
    assert_eq!(
        last.3.as_deref(),
        Some("already installed for the same lock file")
    );
    assert!(w.extra.copy.join("node_modules/a/i.js").is_file());
    assert!(!world.data.join("ready/x").exists());
}

#[cfg(unix)]
#[test]
fn a_pipe_is_not_copied() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, to) = (tmp.path().join("from"), tmp.path().join("to"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&to).unwrap();
    crate::fifo::make(&from.join(".env"));
    let said = crate::fifo::in_time(move || {
        let _tmp = tmp;
        copy_file(&from, &to, ".env")
    });
    assert_eq!(said.unwrap_err(), "isn't a file.");
}

/// Its values can't be hidden, so the task stops with a reason. This comes before the files are copied.
#[cfg(unix)]
#[test]
fn a_pipe_with_the_values_of_a_project_stops_with_a_reason() {
    let tmp = tempfile::tempdir().unwrap();
    crate::fifo::make(&tmp.path().join(".env"));
    let said = crate::fifo::in_time(move || env_text(&tmp.path().join(".env")));
    assert!(said.unwrap_err().text.contains("can't read the .env file"));
}
