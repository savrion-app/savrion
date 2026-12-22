//! Saved resets of a Codex plan, with the pretend Codex of `crates/agents/examples/pretend-codex.rs` as a real program. One yes
//! of the user uses one reset, whatever happens in between. First: cargo build -p agents --example pretend-codex

use crate::window::*;
use protocol::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn pretend() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let target = me.parent().unwrap().parent().unwrap();
    let exe = format!("pretend-codex{}", std::env::consts::EXE_SUFFIX);
    let exe = target.join("examples").join(exe);
    assert!(
        exe.is_file(),
        "first: cargo build -p agents --example pretend-codex"
    );
    exe
}

/// What the pretend accounts have, outside the engine's own folder.
struct Codex {
    home: PathBuf,
}

const SOON: u64 = 1_900_000_000;

impl Codex {
    fn new(p: &Place, name: &str, more: Value) -> Codex {
        let home = p.data().with_file_name(name);
        std::fs::create_dir_all(&home).unwrap();
        let codex = Codex { home };
        let mut state = json!({"id":name,"mail":format!("{name}@example.com"),"five":100,"week":62,
            "credits":[{"id":"later","until":SOON + 864_000},{"id":"first","until":SOON}],"keys":[]});
        for (k, v) in more.as_object().unwrap() {
            state[k] = v.clone();
        }
        codex.put(&state);
        codex
    }
    fn put(&self, state: &Value) {
        std::fs::write(self.home.join("pretend.json"), state.to_string()).unwrap();
    }
    fn set(&self, key: &str, value: Value) {
        let mut state = self.state();
        state[key] = value;
        self.put(&state);
    }
    fn state(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.home.join("pretend.json")).unwrap()).unwrap()
    }
    /// The names of the resets that are left.
    fn left(&self) -> Vec<String> {
        let all = self.state()["credits"].as_array().unwrap().clone();
        all.iter()
            .map(|c| c["id"].as_str().unwrap().into())
            .collect()
    }
    /// Every use that reached Codex: its key and the reset.
    fn asked(&self) -> Vec<(String, Option<String>)> {
        let text = std::fs::read_to_string(self.home.join("asked.txt")).unwrap_or_default();
        text.lines()
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                let of = |k: &str| v[k].as_str().map(String::from);
                (of("idempotencyKey").unwrap(), of("creditId"))
            })
            .collect()
    }
}

fn start(p: &Place, codex: &Path) -> Engine {
    let mut c = p.command("50", &["--fake"]);
    c.env("SAVRION_FAKE_CODEX", pretend())
        .env("PRETEND_CODEX_HOME", codex)
        .env_remove("CODEX_HOME");
    Engine(c.spawn().unwrap())
}

fn info(w: &Window) -> Option<&AgentInfo> {
    w.agents.iter().find(|a| a.kind == AgentKind::Codex)
}

/// With the numbers of the pretend Codex.
async fn window(p: &Place) -> Window {
    let mut w = p.window().await;
    w.until("the plan of Codex", |w| {
        info(w).is_some_and(|a| !a.limits.is_empty())
    })
    .await;
    w
}

/// A window hears of it a moment after the answer.
async fn unsure(w: &mut Window, wanted: bool) {
    w.until(if wanted { "not known" } else { "known" }, |w| {
        let resets = info(w).and_then(|a| a.resets.as_ref());
        resets.is_some_and(|r| r.unsure) == wanted
    })
    .await;
}

async fn look(w: &mut Window, account: &str) -> (Option<ResetOffer>, bool) {
    let call = Call::ResetLook {
        agent: AgentKind::Codex,
        account: account.into(),
    };
    match w.ask(call).await {
        Ok(Reply::ResetOffer { offer, used }) => (offer, used),
        other => panic!("{other:?}"),
    }
}

fn use_it(offer: &ResetOffer) -> Call {
    Call::ResetUse {
        agent: offer.agent,
        account: offer.account.clone(),
        key: offer.key.clone(),
    }
}

fn end(r: Result<Reply, Problem>) -> (ResetEnd, Option<u32>, u32) {
    match r {
        Ok(Reply::ResetUsed {
            end, left, tasks, ..
        }) => (end, left, tasks),
        other => panic!("{other:?}"),
    }
}

fn used(limits: &[Limit]) -> Vec<f32> {
    limits.iter().map(|l| l.used).collect()
}

#[tokio::test]
async fn a_reset_is_used_once_and_the_limits_are_new_at_once() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({}));
    let _engine = start(&p, &codex.home);
    let (mut w, mut other) = (window(&p).await, window(&p).await);
    let resets = info(&w).unwrap().resets.clone().unwrap();
    assert_eq!((resets.count, resets.unsure), (2, false));
    let until: Vec<_> = resets.list.iter().map(|r| r.until.clone()).collect();
    assert!(
        until[0] < until[1] && until[0].is_some(),
        "the first to expire first: {until:?}"
    );

    // Two windows look, and get the same key. Looking uses nothing.
    let offer = look(&mut w, "").await.0.unwrap();
    let theirs = look(&mut other, "").await.0.unwrap();
    assert_eq!((&offer.key, offer.count), (&theirs.key, 2));
    assert_eq!(offer.reset.until, until[0]);
    assert_eq!(used(&offer.limits), [100.0, 62.0]);
    assert!(!offer.again && codex.asked().is_empty());
    // A UUID, as OpenAI recommends.
    assert_eq!(
        offer.key.split('-').map(str::len).collect::<Vec<_>>(),
        [8, 4, 4, 4, 12]
    );

    assert_eq!(
        end(w.ask(use_it(&offer)).await),
        (ResetEnd::Used, Some(1), 0)
    );
    assert_eq!(
        codex.asked(),
        [(offer.key.clone(), Some("first".to_string()))]
    );
    for w in [&mut w, &mut other] {
        w.until("the new numbers", |w| {
            info(w).is_some_and(|a| used(&a.limits) == [0.0, 0.0])
        })
        .await;
        assert_eq!(info(w).unwrap().resets.as_ref().unwrap().count, 1);
    }
    // The question that was still open in the other window, and the same one again: nothing goes to Codex.
    for w in [&mut other, &mut w] {
        assert_eq!(
            end(w.ask(use_it(&offer)).await),
            (ResetEnd::Already, Some(1), 0)
        );
    }
    assert_eq!(
        (codex.asked().len(), codex.left()),
        (1, vec!["later".into()])
    );

    // The next one is another yes, with another key.
    let next = look(&mut w, "").await.0.unwrap();
    assert_ne!(next.key, offer.key);
    // An old question can't use the next one either.
    let late = other.ask(use_it(&offer)).await.unwrap_err();
    assert!(late.text.contains("nothing was used"), "{late:?}");
    codex.set("five", json!(40));
    let next = look(&mut w, "").await.0.unwrap();
    assert_eq!(
        end(w.ask(use_it(&next)).await),
        (ResetEnd::Used, Some(0), 0)
    );
    w.until("none left", |w| info(w).is_some_and(|a| a.resets.is_none()))
        .await;
    assert_eq!(look(&mut w, "").await, (None, false));
}

#[tokio::test]
async fn a_double_click_and_a_second_window_use_one() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({"next":"slow"}));
    let _engine = start(&p, &codex.home);
    let (mut w, mut other) = (window(&p).await, window(&p).await);
    let offer = look(&mut w, "").await.0.unwrap();
    // Many presses at the same moment, in two windows. Whichever comes first uses it, and the others hear that.
    let ids = 901..921;
    for id in ids.clone() {
        w.send(id, use_it(&offer)).await;
    }
    let theirs = end(other.ask(use_it(&offer)).await).0;
    w.until("all answers", |w| {
        ids.clone().all(|id| w.replies.contains_key(&id))
    })
    .await;
    let mut ends = vec![theirs];
    for id in ids {
        ends.push(end(w.replies.remove(&id).unwrap()).0);
    }
    let count = |e| ends.iter().filter(|x| **x == e).count();
    assert_eq!(
        (count(ResetEnd::Used), count(ResetEnd::Already)),
        (1, 20),
        "{ends:?}"
    );
    assert_eq!((codex.asked().len(), codex.left().len()), (1, 1));
}

#[tokio::test]
async fn a_lost_answer_is_asked_again_with_the_same_key() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({"next":"lost-before"}));
    let _engine = start(&p, &codex.home);
    let mut w = window(&p).await;

    // Codex ended before it did anything. Nobody knows, until the user asks again.
    let offer = look(&mut w, "").await.0.unwrap();
    assert_eq!(end(w.ask(use_it(&offer)).await).0, ResetEnd::Unsure);
    unsure(&mut w, true).await;
    let again = look(&mut w, "").await.0.unwrap();
    assert_eq!((again.again, &again.key), (true, &offer.key));
    // OpenAI took it this time, but Codex gave up before it heard so. A look tells that it's gone.
    codex.set("next", json!("late"));
    assert_eq!(
        end(w.ask(use_it(&again)).await),
        (ResetEnd::Used, Some(1), 0)
    );
    let asked = codex.asked();
    assert_eq!(asked.len(), 2);
    assert!(asked.iter().all(|a| *a == asked[0]), "{asked:?}");
    assert_eq!(codex.left(), ["later"]);
    unsure(&mut w, false).await;

    // A version that only says how many there are can't tell that. The same key does.
    codex.set("version", json!("0.141.0"));
    codex.set("five", json!(100));
    codex.set("credits", json!([{"id":"a"},{"id":"b"}]));
    codex.set("next", json!("lost-after"));
    let offer = look(&mut w, "").await.0.unwrap();
    assert!(!offer.reset.dated && offer.reset.until.is_none());
    assert_eq!(end(w.ask(use_it(&offer)).await).0, ResetEnd::Unsure);
    assert_eq!(
        end(w.ask(use_it(&offer)).await),
        (ResetEnd::Already, Some(1), 0)
    );
    let asked = codex.asked();
    assert_eq!(asked[2..], [(offer.key.clone(), None), (offer.key, None)]);
    assert_eq!(codex.left().len(), 1);
}

#[tokio::test]
async fn a_restart_halfway_keeps_the_same_key() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({"next":"slow"}));
    let engine = start(&p, &codex.home);
    let mut w = window(&p).await;
    let offer = look(&mut w, "").await.0.unwrap();
    w.send(901, use_it(&offer)).await;
    // Codex has it, and Savrion is killed before the answer.
    let began = std::time::Instant::now();
    while codex.asked().is_empty() {
        assert!(began.elapsed().as_secs() < 20);
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    drop(engine);
    drop(w);
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;

    let _engine = start(&p, &codex.home);
    let mut w = window(&p).await;
    let there = codex.left().len() == 2;
    unsure(&mut w, true).await;
    // Nothing goes by itself after the start.
    assert_eq!(codex.asked().len(), 1);
    if there {
        let again = look(&mut w, "").await.0.unwrap();
        assert_eq!((again.again, &again.key), (true, &offer.key));
        assert_eq!(end(w.ask(use_it(&again)).await).0, ResetEnd::Used);
        assert_eq!(codex.asked()[1].0, offer.key);
    } else {
        // It had gone through, and the look finds that out.
        assert!(look(&mut w, "").await.1);
    }
    assert_eq!(codex.left(), ["later"]);
    unsure(&mut w, false).await;
}

/// Somebody else signs in while the end of a use isn't known: the old key stays for when the first one is back.
#[tokio::test]
async fn an_unsettled_key_is_never_replaced() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({"next":"lost-before"}));
    let engine = start(&p, &codex.home);
    let mut w = window(&p).await;
    let offer = look(&mut w, "").await.0.unwrap();
    assert_eq!(end(w.ask(use_it(&offer)).await).0, ResetEnd::Unsure);
    codex.set("id", json!("somebody"));
    let theirs = look(&mut w, "").await.0.unwrap();
    assert!(!theirs.again && theirs.key != offer.key);
    codex.set("id", json!("usual"));
    drop(engine);
    let engine = start(&p, &codex.home);
    let mut w = window(&p).await;
    for _ in 0..2 {
        let back = look(&mut w, "").await.0.unwrap();
        assert_eq!((back.again, &back.key), (true, &offer.key));
    }
    drop(engine);

    // Notes that nobody can read: no new key, also after another start.
    std::fs::write(p.data().join("resets.json"), "{").unwrap();
    for _ in 0..2 {
        let engine = start(&p, &codex.home);
        let mut w = window(&p).await;
        let call = Call::ResetLook {
            agent: AgentKind::Codex,
            account: "".into(),
        };
        let no = w.ask(call).await.unwrap_err();
        assert!(no.text.contains("can’t read its notes"), "{no:?}");
        drop(engine);
    }
    assert_eq!(codex.asked().len(), 1);
}

#[tokio::test]
async fn what_changed_since_the_question_uses_nothing() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({}));
    let _engine = start(&p, &codex.home);
    let mut w = window(&p).await;

    // The limit started again by itself while the question was open.
    let offer = look(&mut w, "").await.0.unwrap();
    codex.set("five", json!(3));
    codex.set("week", json!(3));
    let no = w.ask(use_it(&offer)).await.unwrap_err();
    assert!(no.text.contains("limit changed"), "{no:?}");
    // Another account signed in there.
    let offer = look(&mut w, "").await.0.unwrap();
    codex.set("id", json!("somebody"));
    let no = w.ask(use_it(&offer)).await.unwrap_err();
    assert!(no.text.contains("another account"), "{no:?}");
    // It's used or expired elsewhere.
    let offer = look(&mut w, "").await.0.unwrap();
    codex.set("credits", json!([]));
    assert_eq!(
        end(w.ask(use_it(&offer)).await),
        (ResetEnd::Gone, Some(0), 0)
    );
    w.until("none", |w| info(w).unwrap().resets.is_none()).await;
    // A key that Savrion never gave out.
    let made_up = Call::ResetUse {
        agent: AgentKind::Codex,
        account: "".into(),
        key: "mine".into(),
    };
    assert!(w.ask(made_up).await.is_err());
    assert!(codex.asked().is_empty(), "none of these reached Codex");

    // Codex says there is nothing to start again: the reset stays.
    codex.set("credits", json!([{"id":"c","until":SOON}]));
    codex.set("next", json!("nothing"));
    let offer = look(&mut w, "").await.0.unwrap();
    assert_eq!(
        end(w.ask(use_it(&offer)).await),
        (ResetEnd::Nothing, Some(1), 0)
    );
    assert_eq!(codex.left(), ["c"]);
}

#[tokio::test]
async fn an_older_codex_shows_nothing_and_uses_nothing() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({"version":"0.140.0"}));
    let _engine = start(&p, &codex.home);
    let mut w = window(&p).await;
    assert!(info(&w).unwrap().resets.is_none());
    assert_eq!(look(&mut w, "").await, (None, false));
    // Claude never tells it, so nothing starts for it.
    let claude = Call::ResetLook {
        agent: AgentKind::Claude,
        account: "".into(),
    };
    assert!(w.ask(claude).await.is_err());
    assert!(codex.asked().is_empty());
}

#[tokio::test]
async fn it_is_for_the_account_that_was_chosen() {
    let p = Place::new();
    let (usual, work) = (
        Codex::new(&p, "usual", json!({})),
        Codex::new(&p, "work", json!({"five":90})),
    );
    let _engine = start(&p, &usual.home);
    let mut w = window(&p).await;
    w.ask(Call::AccountAdd {
        agent: AgentKind::Codex,
        name: "Work".into(),
        folder: Some(work.home.to_string_lossy().into_owned()),
        same: false,
    })
    .await
    .unwrap();
    w.ask(Call::AgentsCheck {}).await.unwrap();
    let mine = |w: &Window| info(w).unwrap().accounts[0].clone();
    w.until("the account", |w| {
        let accounts = &info(w).unwrap().accounts;
        accounts.first().is_some_and(|a| a.resets.is_some())
    })
    .await;
    let id = mine(&w).id;
    assert_eq!(mine(&w).resets.unwrap().count, 2);
    let offer = look(&mut w, &id).await.0.unwrap();
    assert_eq!((&offer.account, offer.limits[0].used), (&id, 90.0));
    // The key of one account does nothing for the other.
    let crossed = Call::ResetUse {
        agent: AgentKind::Codex,
        account: "".into(),
        key: offer.key.clone(),
    };
    assert!(w.ask(crossed).await.is_err());
    assert_eq!(end(w.ask(use_it(&offer)).await).0, ResetEnd::Used);
    assert_eq!((work.left().len(), usual.left().len()), (1, 2));
    assert!(usual.asked().is_empty());
    w.until("the new numbers", |w| used(&mine(w).limits) == [0.0, 0.0])
        .await;
    assert_eq!(used(&info(&w).unwrap().limits), [100.0, 62.0]);
}

#[tokio::test]
async fn what_waits_for_the_limit_goes_on_as_the_user_set_it() {
    let p = Place::new();
    let codex = Codex::new(&p, "usual", json!({}));
    let _engine = start(&p, &codex.home);
    let mut w = window(&p).await;
    let project = w.add_project(&p.project()).await;
    let mut tasks = vec![];
    for _ in 0..3 {
        let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
        if let Call::TaskStart { agent, .. } = &mut call {
            *agent = AgentKind::Codex;
        }
        let Ok(Reply::Task { task }) = w.ask(call).await else {
            panic!()
        };
        w.state(&task.id, TaskState::Failed).await;
        assert_eq!(
            w.task(&task.id).problem.as_ref().unwrap().kind,
            ProblemKind::PlanLimit
        );
        tasks.push(task.id);
    }
    // The first may go on by itself, the second not, and the third has a message for when the limit starts again.
    let on = Call::TaskGoesOn {
        task: tasks[0].clone(),
        on: true,
    };
    w.ask(on).await.unwrap();
    let mut held = send_call(&tasks[2], "append held.txt", When::WhenDone);
    if let Call::TaskSend { limit, .. } = &mut held {
        *limit = Some("5 hours".into());
    }
    w.ask(held).await.unwrap();

    let offer = look(&mut w, "").await.0.unwrap();
    let (how, _, went) = end(w.ask(use_it(&offer)).await);
    assert_eq!((how, went), (ResetEnd::Used, 2));
    w.until("two go on", |w| {
        w.task(&tasks[0]).state != TaskState::Failed && w.task(&tasks[2]).queue.is_empty()
    })
    .await;
    let chat = w.chat(&tasks[0]).await;
    assert!(chat.iter().any(|e| matches!(e.body, Body::WentOn {})));
    assert_eq!(w.task(&tasks[0]).goes_on, Some(GoesOn { at: None }));
    assert_eq!(w.task(&tasks[1]).state, TaskState::Failed);

    // Used on the maker's own page: the user comes back, and what waits goes on after one look.
    let on = Call::TaskGoesOn {
        task: tasks[1].clone(),
        on: true,
    };
    codex.set("five", json!(100));
    let back = || Call::ResetBack {
        agent: AgentKind::Codex,
        account: "".into(),
    };
    w.ask(back()).await.unwrap();
    w.ask(on).await.unwrap();
    assert_eq!(w.task(&tasks[1]).state, TaskState::Failed, "still full");
    codex.set("five", json!(0));
    w.ask(back()).await.unwrap();
    w.until("it goes on", |w| {
        w.task(&tasks[1]).state != TaskState::Failed
    })
    .await;
    assert_eq!(codex.asked().len(), 1);
}
