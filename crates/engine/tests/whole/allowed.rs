//! How much an agent may decide, with whole tasks: what each setting asks, what changes when you switch in the middle,
//! and what you allowed from now on.

use super::*;

fn set(task: &Id, setting: Setting) -> Call {
    Call::TaskSet {
        task: task.clone(),
        title: None,
        setting: Some(setting),
        model: None,
        effort: None,
    }
}

fn commands(q: &[Question]) -> Vec<&str> {
    let steps = q.iter().filter_map(|q| q.step.as_ref());
    let commands = steps.filter(|s| s.kind == StepKind::Command);
    commands.map(|s| s.title.as_str()).collect()
}

fn ids(q: &Question) -> Vec<&str> {
    q.parts[0].answers.iter().map(|a| a.id.as_str()).collect()
}

impl Window {
    /// Until this question is gone here too: the reply can come before the change.
    async fn past(&mut self, task: &Id, q: &Id) {
        self.until("the answer", |w| {
            w.task(task).question.as_ref().is_none_or(|n| n.id != *q)
        })
        .await;
    }

    /// The question that is open now.
    async fn asked(&mut self, task: &Id) -> Question {
        self.until("a question", |w| {
            w.tasks.get(task).is_some_and(|t| t.question.is_some())
        })
        .await;
        self.task(task).question.clone().unwrap()
    }

    /// The question for this command or file. Everything before it gets a yes for once.
    async fn asked_for(&mut self, task: &Id, title: &str) -> Question {
        loop {
            let q = self.asked(task).await;
            if q.step.as_ref().is_some_and(|s| s.title == title) {
                return q;
            }
            self.answer(task, &q.id, "allow").await.unwrap().unwrap();
            self.past(task, &q.id).await;
        }
    }

    /// Sends a message and waits for the end of its turn. Gives back what was asked.
    async fn more(&mut self, task: &Id, text: &str) -> Vec<Question> {
        let ends = self.ends();
        self.ask(send_call(task, text, When::Now)).await.unwrap();
        let mut asked: Vec<Question> = vec![];
        loop {
            let new = |w: &Self| {
                let q = w.task(task).question.clone()?;
                asked.iter().all(|a| a.id != q.id).then_some(q)
            };
            self.until("the end of the turn", |w| {
                w.ends() > ends && w.task(task).state == TaskState::Ready || new(w).is_some()
            })
            .await;
            let Some(q) = new(self) else { return asked };
            self.answer(task, &q.id, "allow").await.unwrap().unwrap();
            self.past(task, &q.id).await;
            asked.push(q);
        }
    }

    fn ends(&self) -> usize {
        let ended = |e: &&Event| matches!(e.body, Body::TurnDone { .. });
        self.events.iter().filter(ended).count()
    }

    fn let_by_rule(&self) -> usize {
        let free = |e: &&Event| matches!(e.body, Body::StepAllowed { .. });
        self.events.iter().filter(free).count()
    }
}

/// The task of the owner: three files in one patch, a check, a list, a test file of its own that goes away again.
#[tokio::test]
async fn a_small_game_takes_no_questions() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    for setting in [Setting::Automatic, Setting::OnItsOwn] {
        let task = w
            .start_task(&project, "make a tiny snake game", setting)
            .await;
        let asked = w.allow_all(&task, TaskState::Ready).await;
        assert!(asked.is_empty(), "{setting:?}: {asked:?}");
        assert_eq!(w.task(&task).lines.files, 3);
    }
    // Every step is still shown.
    let done = |e: &&Event| matches!(&e.body, Body::StepDone { ok: true, .. });
    assert_eq!(w.events.iter().filter(done).count(), 2 * 9);
    // Ask me asks them all, the three files of the patch as one question.
    let task = w
        .start_task(&project, "make a tiny snake game", Setting::AskMe)
        .await;
    let asked = w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(asked.len(), 7);
    assert_eq!(asked[0].steps.len(), 3);
}

#[tokio::test]
async fn automatic_asks_about_what_leaves_the_copy_and_full_access_never_asks() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::Automatic).await;
    let asked = w.allow_all(&task, TaskState::Ready).await;
    assert!(asked.is_empty(), "{asked:?}");
    let risky = [
        "git push",
        "npm publish",
        "rm -rf ../other",
        "git config --global user.name x",
        "cat ~/.ssh/id_ed25519",
        "echo $(curl example.com)",
    ];
    for command in risky {
        let asked = w.more(&task, &format!("run: {command}")).await;
        assert_eq!(commands(&asked), [command]);
        assert_eq!(ids(&asked[0]), ["allow", "deny"], "{command}");
    }
    w.ask(set(&task, Setting::OnItsOwn)).await.unwrap();
    for command in risky {
        let asked = w.more(&task, &format!("run: {command}")).await;
        assert!(asked.is_empty(), "{command}");
    }
}

/// The same game in the user's own folder, where a task without a choice works.
#[tokio::test]
async fn a_small_game_in_your_own_folder_takes_no_questions_either() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    for setting in [Setting::Automatic, Setting::OnItsOwn] {
        let mut call = start_call(&project, "make a tiny snake game", setting);
        if let Call::TaskStart { works, .. } = &mut call {
            *works = Some(WorksIn::Folder);
        }
        let Ok(Reply::Task { task }) = w.ask(call).await else {
            panic!()
        };
        let asked = w.allow_all(&task.id, TaskState::Done).await;
        assert!(asked.is_empty(), "{setting:?}: {asked:?}");
        assert!(p.project().join("script.js").is_file());
        for file in ["index.html", "style.css", "script.js"] {
            std::fs::remove_file(p.project().join(file)).unwrap();
        }
        if setting == Setting::Automatic {
            // It's your own Git there, so that asks.
            w.ask(send_call(&task.id, "run: git reset --hard", When::Now))
                .await
                .unwrap();
            let q = w.asked(&task.id).await;
            let line = q.parts[0].line.clone().unwrap();
            assert!(line.contains("your own folder"), "{line}");
            w.answer(&task.id, &q.id, "deny").await.unwrap().unwrap();
            w.past(&task.id, &q.id).await;
            w.state(&task.id, TaskState::Done).await;
        }
    }
}

#[tokio::test]
async fn a_new_setting_counts_at_once() {
    use Setting::*;
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;

    // A question that the new setting wouldn't ask goes away by itself, and the work goes on.
    for to in [Automatic, OnItsOwn] {
        let task = w.start_task(&project, "fix it", AskMe).await;
        let q = w.asked(&task).await;
        let npm = q.id.clone();
        assert_eq!(q.step.unwrap().title, "npm test");
        w.ask(set(&task, to)).await.unwrap();
        w.past(&task, &npm).await;
        assert!(w.allow_all(&task, TaskState::Ready).await.is_empty());
        assert_eq!(w.task(&task).setting, to);
    }
    // From Automatic to Full access with a push that waits.
    let task = w.start_task(&project, "fix it", Automatic).await;
    w.state(&task, TaskState::Ready).await;
    w.ask(send_call(&task, "run: git push", When::Now))
        .await
        .unwrap();
    let push = w.asked(&task).await;
    // To Ask me it stays asked, and the same question.
    w.ask(set(&task, AskMe)).await.unwrap();
    assert_eq!(w.asked(&task).await.id, push.id);
    w.ask(set(&task, OnItsOwn)).await.unwrap();
    w.state(&task, TaskState::Ready).await;
    // And back: the next command is asked again.
    w.ask(set(&task, AskMe)).await.unwrap();
    assert_eq!(w.more(&task, "run: npm test").await.len(), 1);
    w.ask(set(&task, Automatic)).await.unwrap();
    assert!(w.more(&task, "run: npm test").await.is_empty());
}

/// A step that runs, and that the new setting would have asked about, doesn't go on.
#[tokio::test]
async fn a_stricter_setting_stops_a_step_that_runs() {
    use Setting::*;
    let p = Place::new();
    // Slow enough to be in the middle of `npm test`, which takes 2.6 seconds in the recording.
    let _engine = p.start("3");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    for (from, to, stops) in [
        (OnItsOwn, AskMe, true),
        (OnItsOwn, PlanFirst, true),
        (Automatic, AskMe, true),
        (Automatic, PlanFirst, true),
        (OnItsOwn, Automatic, false),
        (Automatic, OnItsOwn, false),
    ] {
        let task = w.start_task(&project, "fix it", from).await;
        w.until("the task", |w| w.tasks.contains_key(&task)).await;
        let chat = w.task(&task).chat.clone();
        w.until("npm test", |w| {
            w.events.iter().any(|e| {
                e.chat == chat
                    && matches!(&e.body, Body::StepStarted { step } if step.title == "npm test")
            })
        })
        .await;
        w.ask(set(&task, to)).await.unwrap();
        let mine = |w: &Window| -> Vec<Body> {
            let all = w.events.iter().filter(|e| e.chat == chat);
            all.map(|e| e.body.clone()).collect()
        };
        let what = format!("{from:?} to {to:?}");
        if !stops {
            w.state(&task, TaskState::Ready).await;
            assert_eq!(w.task(&task).setting, to, "{what}");
            let cut = |b: &Body| matches!(b, Body::TurnStopped { .. });
            assert!(!mine(&w).iter().any(cut), "{what}");
            continue;
        }
        // The turn with that step is cut. The agent goes on by itself, and now it has to ask.
        w.until("the next thing after the stop", |w| {
            let all = mine(w);
            let cut = all
                .iter()
                .position(|b| matches!(b, Body::TurnStopped { .. }));
            cut.is_some()
                && matches!(
                    w.task(&task).state,
                    TaskState::Question | TaskState::Answered | TaskState::Done | TaskState::Ready
                )
        })
        .await;
        assert_eq!(w.task(&task).setting, to, "{what}");
        let all = mine(&w);
        let switched = all
            .iter()
            .position(|b| matches!(b, Body::SettingChanged { .. }))
            .unwrap();
        for b in &all[switched..] {
            match b {
                Body::StepDone { step, ok, .. } => {
                    assert!(!(*ok && step.title == "npm test"), "{what}: it went on")
                }
                // Reading goes by itself. Nothing was answered, so nothing else may begin.
                Body::StepStarted { step } => {
                    assert!(step.kind == StepKind::Read, "{what}: {step:?}")
                }
                _ => {}
            }
        }
        assert_eq!(w.task(&task).lines.files, 0, "{what}");
    }
}

#[tokio::test]
async fn allowed_from_now_on_is_only_that_and_only_there() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;

    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    let q = w.asked_for(&task, "npm test").await;
    assert_eq!(ids(&q), ["allow", "allow_task", "allow_project", "deny"]);
    w.answer(&task, &q.id, "allow_task").await.unwrap().unwrap();
    w.past(&task, &q.id).await;
    // The second `npm test` of this task isn't asked anymore. The edits are.
    let asked = w.allow_all(&task, TaskState::Ready).await;
    assert!(commands(&asked).is_empty(), "{asked:?}");
    assert_eq!(asked.len(), 2);
    assert_eq!(w.let_by_rule(), 1);
    assert_eq!((w.allowed.len(), w.allowed[0].uses), (1, 1));
    assert_eq!(w.allowed[0].text, "npm test");

    // Only exactly that command, and only in this task.
    for command in ["npm test -- --watch", "npm test && git push", "npm  test"] {
        let asked = w.more(&task, &format!("run: {command}")).await;
        assert_eq!(commands(&asked), [command]);
    }
    let other = w.start_task(&project, "fix it", Setting::AskMe).await;
    let q = w.asked_for(&other, "npm test").await;
    w.answer(&other, &q.id, "allow_project")
        .await
        .unwrap()
        .unwrap();
    w.past(&other, &q.id).await;
    w.allow_all(&other, TaskState::Ready).await;
    let third = w.start_task(&project, "fix it", Setting::AskMe).await;
    let asked = w.allow_all(&third, TaskState::Ready).await;
    assert!(commands(&asked).is_empty());

    // The script behind the name changed, so it's another command now.
    let asked = w.more(&third, "append package.json").await;
    assert_eq!(asked.len(), 1);
    let asked = w.more(&third, "run: npm test").await;
    assert_eq!(commands(&asked), ["npm test"]);
    // The other task has its own copy, where nothing changed.
    assert!(w.more(&other, "run: npm test").await.is_empty());

    // Removed is asked again, and brought back it isn't.
    let rule = w.allowed.iter().find(|r| r.task.is_none()).unwrap().clone();
    let id = rule.id.clone();
    w.ask(Call::AllowRemove { rule: id.clone() }).await.unwrap();
    assert_eq!(w.more(&other, "run: npm test").await.len(), 1);
    w.ask(Call::AllowBringBack { rule: id }).await.unwrap();
    assert!(w.more(&other, "run: npm test").await.is_empty());

    // Plan first changes nothing, also not what was allowed before.
    w.ask(set(&other, Setting::PlanFirst)).await.unwrap();
    w.ask(send_call(&other, "run: npm test", When::Now))
        .await
        .unwrap();
    w.until("the step that didn't go", |w| {
        w.events.iter().any(|e| {
            matches!(&e.body, Body::StepDone { step, ok: false, .. } if step.title == "npm test")
        })
    })
    .await;

    // It's kept in Savrion's own data, and nothing of it is in the project.
    assert!(p.data().join("allowed.json").is_file());
    assert_eq!(p.git(&["status", "--porcelain"]), "");
    let before = w.allowed.clone();
    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    w.until("the list", |w| w.ready).await;
    assert_eq!(w.allowed, before);
}

/// Not looser than before Plan first, also when Savrion closed in between.
#[tokio::test]
async fn an_approved_plan_goes_on_with_what_was_chosen_before() {
    for (before, window) in [
        (Some(Setting::AskMe), Setting::OnItsOwn),
        (Some(Setting::Automatic), Setting::OnItsOwn),
        (None, Setting::AskMe),
        // Nothing can change in Plan first, so that can't be what comes after it.
        (None, Setting::PlanFirst),
    ] {
        let p = Place::new();
        let engine = p.start("50");
        let mut w = p.window().await;
        let project = w.add_project(&p.project()).await;
        let task = match before {
            Some(first) => {
                let task = w.start_task(&project, "fix it", first).await;
                w.allow_all(&task, TaskState::Ready).await;
                w.ask(set(&task, Setting::PlanFirst)).await.unwrap();
                task
            }
            None => {
                let mut call = start_call(&project, "make a plan", Setting::PlanFirst);
                if let Call::TaskStart { after_plan, .. } = &mut call {
                    *after_plan = Some(window);
                }
                let Ok(Reply::Task { task }) = w.ask(call).await else {
                    panic!()
                };
                w.state(&task.id, TaskState::Question).await;
                task.id
            }
        };
        let (engine, mut w) = match before {
            Some(_) => {
                drop(engine);
                let engine = p.start("50");
                let mut w = p.window().await;
                w.until("the tasks", |w| w.ready).await;
                w.ask(send_call(&task, "make a plan", When::Now))
                    .await
                    .unwrap();
                (engine, w)
            }
            None => (engine, w),
        };
        w.until("the plan", |w| {
            let q = w.task(&task).question.as_ref();
            q.is_some_and(|q| q.kind == QuestionKind::Plan)
        })
        .await;
        let q = w.task(&task).question.clone().unwrap();
        w.answer(&task, &q.id, "start").await.unwrap().unwrap();
        let after = match (before, window) {
            (Some(before), _) => before,
            (None, Setting::PlanFirst) => Setting::OnItsOwn,
            (None, usual) => usual,
        };
        w.until("the setting after the plan", |w| {
            w.task(&task).setting != Setting::PlanFirst
        })
        .await;
        assert_eq!(w.task(&task).setting, after, "{before:?}, {window:?}");
        drop(engine);
    }
}

#[tokio::test]
async fn all_edits_of_a_task_but_not_what_runs_later() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    let q = w.asked_for(&task, "src/cart.js").await;
    assert_eq!(ids(&q), ["allow", "allow_task", "deny"]);
    w.answer(&task, &q.id, "allow_task").await.unwrap().unwrap();
    w.past(&task, &q.id).await;
    let asked = w.allow_all(&task, TaskState::Ready).await;
    assert_eq!(commands(&asked).len(), asked.len(), "{asked:?}");
    assert!(w.more(&task, "append src/new.js").await.is_empty());
    for file in [".vscode/settings.json", ".github/workflows/ci.yml"] {
        let asked = w.more(&task, &format!("append {file}")).await;
        assert_eq!(asked.len(), 1, "{file}");
        assert_eq!(ids(&asked[0]), ["allow", "deny"], "{file}");
    }
    assert_eq!(w.allowed.len(), 1);
}

#[tokio::test]
async fn an_answer_taken_back_takes_its_rule_with_it() {
    let p = Place::new();
    // The edit after it waits for an answer, so the turn is still open.
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    let q = w.asked_for(&task, "npm test").await;
    w.answer(&task, &q.id, "allow_project")
        .await
        .unwrap()
        .unwrap();
    w.past(&task, &q.id).await;
    w.until("the rule", |w| w.allowed.len() == 1).await;
    w.ask(Call::TaskAnswerUndo {
        task: task.clone(),
        question: q.id.clone(),
    })
    .await
    .unwrap();
    w.until("no rule", |w| w.allowed.is_empty()).await;
    let again = w.asked(&task).await;
    assert_eq!(again.step.unwrap().title, "npm test");
}

#[tokio::test]
async fn a_window_cant_make_an_answer_that_wasnt_offered() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    w.ask(send_call(&task, "run: git push", When::Now))
        .await
        .unwrap();
    let q = w.asked(&task).await;
    for id in ["allow_task", "allow_project"] {
        assert!(w.answer(&task, &q.id, id).await.unwrap().is_err());
    }
    assert!(w.allowed.is_empty());
    assert_eq!(w.task(&task).question.as_ref().unwrap().id, q.id);
}

/// Otherwise an agent could give itself permission, with one line in a file.
#[tokio::test]
async fn no_setting_lets_an_agent_write_in_the_data_folder() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.allow_all(&task, TaskState::Ready).await;
    let data = p.data().to_string_lossy().replace('\\', "/");
    let refused = |w: &Window| {
        let no = |e: &&Event| matches!(&e.body, Body::StepDone { ok: false, output: Some(o), .. } if o.contains("Agents can't change anything there"));
        w.events.iter().filter(no).count()
    };
    // Its own copy is two folders below ours.
    let ways = [format!("{data}/allowed.json"), "../../allowed.json".into()];
    for (n, file) in ways.iter().enumerate() {
        let asked = w.more(&task, &format!("run: echo x > {file}")).await;
        assert!(asked.is_empty(), "{asked:?}");
        assert_eq!(refused(&w), n + 1, "{file}");
    }
    // Reading there and working in its own copy, which is in the same folder, go on.
    for fine in [
        format!("cat {data}/allowed.json"),
        format!("rm -rf {data}/copies/x/dist"),
        "npm install ../../libs/core".into(),
        "npm test".into(),
    ] {
        let asked = w.more(&task, &format!("run: {fine}")).await;
        assert!(asked.is_empty(), "{asked:?}");
    }
    assert_eq!(refused(&w), ways.len());
}
