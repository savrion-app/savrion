//! Limits on use that the user sets: the agent ends its step, and then one question comes.

use crate::window::*;
use protocol::*;

fn start(p: &Place, tokens: u32) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    Engine(
        c.env("SAVRION_FAKE_USE", tokens.to_string())
            .spawn()
            .unwrap(),
    )
}

fn cap(unit: CapUnit, per: CapPer, amount: f64) -> Cap {
    let limit = (unit == CapUnit::Percent).then(|| "5 hours".to_string());
    let agent = limit.is_some().then_some(AgentKind::Fake);
    Cap {
        id: Id::new(),
        agent,
        unit,
        per,
        limit,
        amount,
        used: None,
        more: 0.0,
    }
}

async fn set(w: &mut Window, cap: Cap) {
    w.ask(Call::CapSet { cap }).await.unwrap();
}

async fn capped(w: &mut Window, task: &Id) -> Question {
    // Not one that was shown before.
    let old: Vec<Id> = w
        .events
        .iter()
        .filter_map(|e| {
            if let Body::Answered { question, .. } | Body::Expired { question } = &e.body {
                Some(question.clone())
            } else {
                None
            }
        })
        .collect();
    let new = |t: &Task| {
        t.capped
            .as_ref()
            .is_some_and(|c| !old.contains(&c.question))
            && t.state == TaskState::Question
            && t.question.is_some()
    };
    w.until("the question at the limit", |w| {
        w.tasks.get(task).is_some_and(new)
    })
    .await;
    let t = w.task(task).clone();
    let q = t.question.unwrap();
    assert_eq!(q.id, t.capped.unwrap().question);
    q
}

async fn steps(w: &mut Window, task: &Id) -> (usize, usize) {
    let all = w.chat(task).await;
    let n = |f: fn(&Body) -> bool| all.iter().filter(|e| f(&e.body)).count();
    (
        n(|b| matches!(b, Body::StepDone { ok: true, .. })),
        n(|b| matches!(b, Body::TurnStopped { .. })),
    )
}

#[tokio::test]
async fn the_agent_stops_between_steps_and_the_user_says_how_it_goes_on() {
    let p = Place::new();
    let engine = start(&p, 1000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;

    // Nobody set one: nothing is there, and nothing stops.
    assert!(w.caps.is_empty());
    let free = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&free, TaskState::Ready).await;
    let whole = steps(&mut w, &free).await.0;
    assert!(whole > 3, "{whole}");
    // What nobody can know is refused.
    assert!(
        w.ask(Call::CapSet {
            cap: cap(CapUnit::Money, CapPer::Day, 0.0)
        })
        .await
        .is_err()
    );
    let money = Cap {
        agent: Some(AgentKind::Fake),
        ..cap(CapUnit::Money, CapPer::Day, 5.0)
    };
    assert!(w.ask(Call::CapSet { cap: money }).await.is_err());

    set(&mut w, cap(CapUnit::Tokens, CapPer::Task, 2000.0)).await;
    let task = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    let q = capped(&mut w, &task).await;
    assert!(
        q.parts[0]
            .title
            .starts_with("Your limit of 2,000 tokens for a task is reached"),
        "{q:?}"
    );
    let ids: Vec<&str> = q.parts[0].answers.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["more", "free", "other", "stop"]);
    // The step that went over it didn't begin, the one before it is whole, and all of it is still there.
    assert_eq!(steps(&mut w, &task).await, (1, 1));
    assert!(w.chat(&task).await.iter().any(|e| matches!(&e.body, Body::TurnStopped { text: Some(t), .. } if t.contains("Stopped at your limit"))));
    // It stays like that, and an answer that doesn't exist does nothing.
    assert!(w.answer(&task, &q.id, "other").await.unwrap().is_err());

    w.answer(&task, &q.id, "more").await.unwrap().unwrap();
    // The agent goes on by itself, and at the new end it's the same again.
    let rests =
        |w: &Window, t: &Id| matches!(w.task(t).state, TaskState::Ready | TaskState::Answered);
    w.until("the rest", |w| rests(w, &task)).await;
    let at = steps(&mut w, &task).await;
    assert!(at.0 > 1 && at.1 == 1, "{at:?}");
    w.ask(send_call(&task, "append src/cart.js", When::AfterStep))
        .await
        .unwrap();
    let q = capped(&mut w, &task).await;
    assert_eq!(steps(&mut w, &task).await, (at.0, 2));
    w.answer(&task, &q.id, "free").await.unwrap().unwrap();
    for n in 2..5 {
        w.until("the rest", |w| rests(w, &task)).await;
        assert_eq!(steps(&mut w, &task).await.1, 2);
        w.ask(send_call(&task, "append src/cart.js", When::AfterStep))
            .await
            .unwrap();
        w.until("the step", |w| {
            w.events
                .iter()
                .filter(|e| e.task == task && matches!(e.body, Body::StepDone { .. }))
                .count()
                > at.0 + n - 2
        })
        .await;
    }
    w.until("the rest", |w| rests(w, &task)).await;
    assert!(w.task(&task).capped.is_none() && w.task(&task).question.is_none());

    // The same limit counts for the next one. Stop here, and going on asks again before anything begins.
    let next = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    let q = capped(&mut w, &next).await;
    w.answer(&next, &q.id, "stop").await.unwrap().unwrap();
    w.state(&next, TaskState::Stopped).await;
    w.ask(Call::TaskContinue { task: next.clone() })
        .await
        .unwrap();
    capped(&mut w, &next).await;
    drop(engine);

    // After a new start the task is stopped, and the limit still counts.
    let _engine = start(&p, 1000);
    let mut w = p.window().await;
    assert_eq!(w.caps.len(), 1);
    w.state(&next, TaskState::Stopped).await;
    assert!(w.task(&next).capped.is_none());
    w.ask(Call::TaskContinue { task: next.clone() })
        .await
        .unwrap();
    capped(&mut w, &next).await;
    // Without the limit it goes on by itself.
    let id = w.caps[0].id.clone();
    w.ask(Call::CapRemove { id }).await.unwrap();
    w.until("the rest", |w| {
        matches!(w.task(&next).state, TaskState::Ready | TaskState::Answered)
    })
    .await;
    assert!(w.caps.is_empty());
}

#[tokio::test]
async fn a_day_counts_all_tasks_and_a_move_takes_it_along() {
    let p = Place::new();
    let _engine = start(&p, 1000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let first = w.start_task(&project, "fix it", Setting::OnItsOwn).await;
    w.state(&first, TaskState::Ready).await;
    // What was used before the limit counts too.
    set(
        &mut w,
        Cap {
            agent: Some(AgentKind::Fake),
            ..cap(CapUnit::Tokens, CapPer::Day, 2000.0)
        },
    )
    .await;
    w.until("what is used", |w| {
        w.caps
            .first()
            .is_some_and(|c| c.used.is_some_and(|u| u > 2000.0))
    })
    .await;
    let task = w
        .start_task(&project, "make the cart work", Setting::OnItsOwn)
        .await;
    let q = capped(&mut w, &task).await;
    assert!(
        q.parts[0].title.contains("2,000 tokens a day")
            && q.parts[0].line.as_ref().unwrap().starts_with("Today"),
        "{q:?}"
    );
    assert_eq!(steps(&mut w, &task).await, (0, 0));
    // Another agent isn't at this limit, and the work goes on there.
    let to = Call::TaskMove {
        task: task.clone(),
        agent: AgentKind::Claude,
        model: None,
        until: None,
        limit: None,
        account: None,
        handover: None,
    };
    w.ask(to).await.unwrap();
    w.until("the other agent works", |w| {
        w.task(&task).agent == AgentKind::Claude && w.task(&task).capped.is_none()
    })
    .await;
    w.state(&task, TaskState::Ready).await;
}

#[tokio::test]
async fn a_percentage_of_the_plan() {
    let p = Place::new();
    let mut c = p.command("50", &["--fake"]);
    let _engine = Engine(
        c.env("SAVRION_FAKE_LIMITS", "5 hours=80@3h;Week=30")
            .spawn()
            .unwrap(),
    );
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    w.until("the plan", |w| {
        w.agents.iter().any(|a| !a.limits.is_empty())
    })
    .await;
    set(&mut w, cap(CapUnit::Percent, CapPer::Task, 80.0)).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    let q = capped(&mut w, &task).await;
    assert!(
        q.parts[0].title.contains("80% of the plan (5 hours)")
            && q.parts[0].answers[0].label == "Go on until 90%",
        "{q:?}"
    );
    w.answer(&task, &q.id, "more").await.unwrap().unwrap();
    w.allow_all(&task, TaskState::Ready).await;
}

#[tokio::test]
async fn an_automation_stops_there_too_and_waits_for_the_user() {
    let p = Place::new();
    let _engine = start(&p, 1000);
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    set(&mut w, cap(CapUnit::Tokens, CapPer::Task, 2000.0)).await;
    let plan = AutoPlan {
        name: "Update packages".into(),
        project: project.id.clone(),
        text: "fix it".into(),
        agent: AgentKind::Fake,
        model: None,
        effort: None,
        setting: Setting::OnItsOwn,
        starts: Starts::Time {
            every: Every::Day { at: 8 * 60 },
        },
        first: None,
        catch_up: false,
        limit: AutoLimit::default(),
        pause_after: None,
        works: None,
        after_plan: None,
        posts: false,
    };
    let Reply::Auto { auto } = w
        .ask(Call::AutoSet {
            id: None,
            plan,
            on: false,
        })
        .await
        .unwrap()
    else {
        panic!()
    };
    w.ask(Call::AutoRunNow { id: auto.id }).await.unwrap();
    w.until("the task of the run", |w| !w.tasks.is_empty())
        .await;
    let task = w.tasks.keys().next().unwrap().clone();
    let q = capped(&mut w, &task).await;
    assert_eq!(steps(&mut w, &task).await, (1, 1));
    // Nobody answers for the user, also not when it works on its own.
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    assert_eq!(w.task(&task).question.as_ref().map(|x| &x.id), Some(&q.id));
    w.answer(&task, &q.id, "free").await.unwrap().unwrap();
    w.until("the rest", |w| {
        matches!(w.task(&task).state, TaskState::Ready | TaskState::Answered)
    })
    .await;
}
