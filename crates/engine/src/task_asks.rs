//! Questions of an agent: one about several files, one that the agent gave up, and Stop while one is open.

use super::tests::worker;
use super::*;

fn edit(file: &str) -> Step {
    Step {
        id: file.into(),
        kind: StepKind::Edit,
        title: file.into(),
        why: None,
        file: Some(file.into()),
        diff: Some(format!(
            "--- /dev/null\n+++ b/{file}\n@@ -0,0 +1 @@\n+new\n"
        )),
        more: vec![],
    }
}

/// One edit of these files.
fn asks(files: &[(&str, Place)]) -> Out {
    let mut all = files.iter().map(|(f, p)| (edit(f), *p));
    let (step, place) = all.next().unwrap();
    Out::Step {
        ask: "q".into(),
        helper: None,
        step,
        place,
        also: all.collect(),
    }
}

fn given(answer: &str) -> Vec<Given> {
    vec![Given {
        answers: vec![answer.into()],
        text: None,
    }]
}

fn bodies(w: &Worker) -> Vec<Body> {
    let (events, _) = w.e.store.read(&w.task.chat, None, 1000).unwrap();
    events.into_iter().map(|e| e.body).collect()
}

const THREE: [(&str, Place); 3] = [
    ("index.html", Place::Inside),
    ("style.css", Place::Inside),
    ("script.js", Place::Inside),
];

#[tokio::test(flavor = "multi_thread")]
async fn one_edit_of_several_files_is_one_question_and_undo_knows_them_all() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, mut orders, _says) = worker(tmp.path());
    w.extra.copy = tmp.path().join("copies").join("t");
    std::fs::create_dir_all(&w.extra.copy).unwrap();
    std::fs::write(w.extra.copy.join("style.css"), "old").unwrap();
    w.hear(asks(&THREE));
    assert_eq!(w.questions.len(), 1);
    let q = w.task.question.clone().unwrap();
    let names: Vec<&str> = q.steps.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(names, ["index.html", "style.css", "script.js"]);
    assert!(
        orders.try_recv().is_err(),
        "nothing happens before the answer"
    );
    w.answer("q".into(), given("allow")).unwrap();
    assert!(matches!(orders.try_recv(), Ok(In::Allow { ask }) if ask == "q"));
    assert!(orders.try_recv().is_err(), "one answer");
    // How each file was, for taking the answer back.
    let before: Vec<&str> = w.past[0]
        .before
        .iter()
        .map(|b| b.original.path.as_str())
        .collect();
    assert_eq!(before, names);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_file_decides_for_the_whole_edit() {
    let far = ("C:\\other\\start.ts", Place::Outside);
    for setting in [Setting::AskMe, Setting::Automatic, Setting::PlanFirst] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut w, mut orders, _says) = worker(tmp.path());
        w.task.setting = setting;
        w.hear(asks(&[THREE[0], THREE[1], far]));
        let order = orders.try_recv();
        if setting == Setting::PlanFirst {
            assert!(matches!(order, Ok(In::Deny { .. })));
            continue;
        }
        assert!(order.is_err(), "the file outside asks, so the edit asks");
        let q = w.task.question.clone().unwrap();
        assert_eq!(q.steps.len(), 3);
        // Which file it is about is said, though it isn't the first.
        let line = q.parts[0].line.clone().unwrap();
        assert!(
            line.contains(far.0) && !line.contains("index.html"),
            "{line}"
        );
    }
}

/// The owner answered questions of edits that Codex had already given up. The answer did nothing, and nobody said so.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_that_the_agent_gave_up_goes_away_and_a_late_answer_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, mut orders, _says) = worker(tmp.path());
    w.hear(asks(&THREE));
    assert_eq!(w.task.state, TaskState::Question);
    let body = |body| Out::Body { helper: None, body };
    w.hear(body(Body::Expired {
        question: "q".into(),
    }));
    for (file, _) in THREE {
        w.hear(body(Body::StepDone {
            step: edit(file),
            ok: false,
            ms: 0,
            output: Some("Codex gave this up.".into()),
            full: None,
            code: None,
        }));
    }
    assert!(w.task.question.is_none() && w.questions.is_empty());
    assert_eq!(w.task.state, TaskState::Working);
    let late = w.answer("q".into(), given("allow")).unwrap_err();
    assert!(late.text.contains("already given this up"), "{}", late.text);
    assert!(orders.try_recv().is_err(), "the agent hears no yes");
    let all = bodies(&w);
    let count = |f: fn(&Body) -> bool| all.iter().filter(|b| f(b)).count();
    assert_eq!(count(|b| matches!(b, Body::Expired { .. })), 1);
    assert_eq!(count(|b| matches!(b, Body::Answered { .. })), 0);
    assert_eq!(count(|b| matches!(b, Body::StepDone { ok: false, .. })), 3);
    assert_eq!(count(|b| matches!(b, Body::StepDone { ok: true, .. })), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_closes_a_waiting_question_once_and_no_yes_goes_out() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, mut orders, _says) = worker(tmp.path());
    w.hear(asks(&THREE));
    w.stop();
    assert!(w.questions.is_empty());
    // Another window still had the question on its screen. The agent closes it too.
    let _ = w.answer("q".into(), given("allow"));
    w.hear(Out::Body {
        helper: None,
        body: Body::Expired {
            question: "q".into(),
        },
    });
    w.hear(Out::Body {
        helper: None,
        body: Body::TurnStopped { ms: 1, text: None },
    });
    // What the task does after everything it hears.
    w.next();
    assert!(w.task.question.is_none());
    assert_eq!(w.task.state, TaskState::Stopped);
    let mut stops = 0;
    while let Ok(order) = orders.try_recv() {
        assert!(!matches!(order, In::Allow { .. }), "a yes after Stop");
        stops += usize::from(matches!(order, In::Stop));
    }
    assert_eq!(stops, 1);
    let all = bodies(&w);
    let closed = all.iter().filter(|b| matches!(b, Body::Expired { .. }));
    assert_eq!(closed.count(), 1);
}

/// What a tool gives back is saved as a file of the task, and the chat only has where it is.
#[tokio::test(flavor = "multi_thread")]
async fn pictures_of_a_step_are_files_of_the_task() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, _orders, _says) = worker(tmp.path());
    let png = crate::picture::tests::png(10, 10);
    let all = vec![crate::picture::tests::sent(&png), agents::Picture::Address];
    let step = Some("s".to_string());
    w.hear(Out::Pictures {
        helper: None,
        step: step.clone(),
        all,
    });
    let all = bodies(&w);
    let Some(Body::Pictures {
        step: of,
        files,
        why,
    }) = all.last()
    else {
        panic!("{all:?}")
    };
    assert_eq!(*of, step);
    assert!(why.as_ref().unwrap().starts_with("1 picture isn't shown"));
    assert_eq!(std::fs::read(&files[0]).unwrap(), png);
    // Nothing of it stands in the chat file, and a Savrion that doesn't know this event shows a grey line.
    let line = serde_json::to_string(&all.last()).unwrap();
    assert!(
        line.len() < 1000 && line.contains("\"type\":\"pictures\""),
        "{line}"
    );

    // Gone with its task, and not with another one or while a branch of it is there.
    files::clean_of(tmp.path(), &"other".into());
    files::belongs(tmp.path(), &"branch".into(), files);
    files::clean_of(tmp.path(), &"t".into());
    assert!(Path::new(&files[0]).exists());
    let now = std::time::SystemTime::now();
    files::clean(tmp.path(), &["branch".into()], now);
    assert!(Path::new(&files[0]).exists());
    files::clean(tmp.path(), &[], now);
    assert!(!Path::new(&files[0]).exists());
    let (own, _) = crate::picture::keep_all(
        tmp.path(),
        &"t".into(),
        &[crate::picture::tests::sent(&png)],
    );
    files::clean_of(tmp.path(), &"t".into());
    assert!(!Path::new(&own[0]).exists());
}

/// The chat of a user of years doesn't fit in one message, and then it would fail at every try.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_lost_chat_goes_out_short_with_a_file_of_all_of_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, _orders, _says) = worker(tmp.path());
    w.extra.session = Some("gone".into());
    for i in 0..300 {
        let text = format!("message {i} {}", "word ".repeat(200));
        let id = i.to_string();
        assert!(w.add(None, Body::Agent { id, text }));
    }
    let problem = Some(Problem {
        kind: ProblemKind::ChatLost,
        text: "x".into(),
        detail: None,
    });
    w.hear(Out::Gone { problem });
    let (words, _) = w.nudge.clone().unwrap();
    assert!(words.len() < 60_000, "{}", words.len());
    assert!(words.contains("message 0 ") && words.contains("message 299 "));
    // The agent may read that file without a question, as it may read what the user attached.
    let file = words.split("is in the file ").nth(1).unwrap();
    let file = file.split(".md").next().unwrap().to_string() + ".md";
    assert!(files::is_given(&w.e.data, &w.task.id, &file), "{file}");
    let all = std::fs::read_to_string(&file).unwrap();
    assert!((0..300).all(|i| all.contains(&format!("message {i} "))));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_to_a_tool_cant_be_taken_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, mut orders, _says) = worker(tmp.path());
    let answer = |id: &str| Answer {
        id: id.into(),
        label: id.into(),
        line: None,
        main: false,
        preview: None,
        picture: None,
    };
    for (id, other, kept) in [("a", "2", 1), ("b", agents::TO_NOBODY, 0)] {
        let part = Part {
            title: "Which list?".into(),
            line: None,
            answers: vec![answer("1"), answer(other)],
            many: false,
            free: false,
        };
        w.hear(Out::Ask {
            ask: id.into(),
            helper: None,
            question: Question {
                id: id.into(),
                kind: QuestionKind::Choice,
                asked: time::now(),
                parts: vec![part],
                step: None,
                steps: vec![],
                plan: None,
            },
        });
        w.past.clear();
        w.answer(id.into(), given("1")).unwrap();
        assert_eq!(w.past.len(), kept, "{id}");
        assert!(matches!(orders.try_recv(), Ok(In::Answer { .. })));
    }
}

fn on_studio(kind: SpotKind) -> Spot {
    Spot {
        on: "s".into(),
        kind,
        name: "Studio".into(),
        folder: "/home/me/work".into(),
    }
}

/// Codex there got what it may do when its turn began, and keeps it until the turn ends. No step of it asks us anything.
#[tokio::test(flavor = "multi_thread")]
async fn less_access_stops_codex_on_another_computer() {
    use Setting::*;
    let elsewhere = Some(SpotKind::Ssh);
    for (agent, spot, from, to, stops) in [
        (AgentKind::Codex, elsewhere, OnItsOwn, Automatic, true),
        (AgentKind::Codex, elsewhere, OnItsOwn, PlanFirst, true),
        (AgentKind::Codex, elsewhere, Automatic, PlanFirst, true),
        (AgentKind::Codex, elsewhere, Automatic, OnItsOwn, false),
        (AgentKind::Codex, elsewhere, PlanFirst, Automatic, false),
        (AgentKind::Codex, elsewhere, Automatic, Automatic, false),
        // Those ask before each step, so only a step that runs now matters.
        (AgentKind::Codex, None, OnItsOwn, Automatic, false),
        (AgentKind::Claude, elsewhere, OnItsOwn, Automatic, false),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut w, mut orders, _says) = worker(tmp.path());
        (w.task.agent, w.task.setting) = (agent, from);
        w.task.spot = spot.map(on_studio);
        w.task.state = TaskState::Working;
        w.turn = true;
        w.change_setting(Some(to), None, None);
        assert!(matches!(orders.try_recv(), Ok(In::Set { setting: Some(s), .. }) if s == to));
        let stopped = matches!(orders.try_recv(), Ok(In::Stop));
        assert_eq!(stopped, stops, "{agent:?} {spot:?} {from:?} to {to:?}");
        if !stops {
            continue;
        }
        // It isn't over with that: it goes on with what it may do now.
        w.hear(Out::Body {
            helper: None,
            body: Body::TurnStopped { ms: 1, text: None },
        });
        assert!(w.stopping.is_some() && w.only_plan);
        w.stopped();
        // Codex starts again, and hears why.
        assert_eq!(w.task.state, TaskState::Starting);
        let words = w.nudge.as_ref().map(|n| n.0.clone()).unwrap_or_default();
        let less = "gave you less access";
        assert_eq!(words.contains(less), to == Automatic, "{words}");
        assert!(
            !bodies(&w)
                .iter()
                .any(|b| matches!(b, Body::TurnFailed { .. }))
        );
    }
}

/// In Full access the agent decides a question itself after a while. Not whether there is a plan.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_plan_waits_for_the_user() {
    for (id, waits) in [("a", true), ("plan-again", false)] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut w, _orders, _says) = worker(tmp.path());
        w.task.setting = Setting::OnItsOwn;
        let answer = Answer {
            id: id.into(),
            label: "x".into(),
            line: None,
            main: false,
            preview: None,
            picture: None,
        };
        let part = Part {
            title: "x".into(),
            line: None,
            answers: vec![answer],
            many: false,
            free: true,
        };
        let question = Question {
            id: "q".into(),
            kind: QuestionKind::Choice,
            asked: time::now(),
            parts: vec![part],
            step: None,
            steps: vec![],
            plan: None,
        };
        w.hear(Out::Ask {
            ask: "q".into(),
            helper: None,
            question,
        });
        assert_eq!(w.away_at().is_some(), waits, "{id}");
    }
}
