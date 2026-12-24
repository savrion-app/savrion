//! Plan first: the user sees the whole plan before the question about it, whatever Claude Code does with a plan. The words of the
//! model are ours here. So this proves what Claude Code and Savrion do with a plan, not that a real model follows our note.

use super::*;

const PLAN: &str = "# My plan\n\nMARK-PLAN: paint the boat.\n\n1. Sand it\n2. Paint it";
const NEW: &str = "# My new plan\n\nMARK-NEW: only wash the boat.\n\n1. Wash it";

fn leaves(input: Value) -> Value {
    tool("ExitPlanMode", input)
}

/// As our note asks: the plan as an answer, and then the question.
fn plan(text: &str) -> Says {
    says(vec![words(text), leaves(json!({}))])
}

fn answer(ask: Id, id: Option<&str>, text: Option<&str>) -> In {
    let given = Given {
        answers: id.into_iter().map(Into::into).collect(),
        text: text.map(Into::into),
    };
    let given = vec![given];
    In::Answer { ask, given }
}

fn shown(q: &Question) -> (QuestionKind, Option<&str>) {
    (q.kind, q.parts[0].line.as_deref())
}

/// An older plan and what came after it.
fn both(old: &str, new: &str) -> String {
    format!("{old}\n\nClaude added this when it asked:\n\n{new}")
}

/// How often the model wrote this, by the last question that came in.
fn written(api: &Api, what: &str) -> usize {
    let asked = api.asked.lock().unwrap();
    let all = asked.last().unwrap()["messages"].as_array().unwrap();
    let own = all.iter().filter(|m| m["role"] == "assistant");
    own.map(|m| m.to_string().matches(what).count()).sum()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn seen_before_the_start_and_after_a_change() {
    let place = Place::new();
    let file = place.project("yes.txt").display().to_string();
    let write = tool("Write", json!({ "file_path": file, "content": "x" }));
    let api = Api::start(vec![(
        "plan",
        vec![plan(PLAN), plan(NEW), says(vec![write])],
    )])
    .await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:plan", When::WhenDone);
    let (ask, q) = chat.question().await;
    assert_eq!(shown(&q), (QuestionKind::Plan, Some(PLAN)));
    chat.say(answer(ask, None, Some("Only wash it")));
    let (ask, q) = chat.question().await;
    assert_eq!(shown(&q), (QuestionKind::Plan, Some(NEW)));
    assert!(api.heard("The user wants the plan changed: Only wash it"));
    chat.say(answer(ask, Some("start"), None));
    // It may work now, and asks for each step as before.
    let (ask, step) = chat.step().await;
    assert_eq!(step.file.as_deref(), Some("yes.txt"));
    assert!(!place.has("yes.txt"));
    chat.say(In::Allow { ask });
    assert!(matches!(chat.allow_all().await, Body::TurnDone { .. }));
    assert!(place.has("yes.txt"));
    assert_eq!(
        (written(&api, "MARK-PLAN"), written(&api, "MARK-NEW")),
        (1, 1)
    );
}

/// A model that does it the old way. Newer ones refuse that, and say to give the plan as an answer or in a file.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn seen_when_it_was_only_in_the_input() {
    let place = Place::new();
    let old = says(vec![leaves(json!({ "plan": PLAN }))]);
    let api = Api::start(vec![("plan", vec![old, plan(PLAN)])]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:plan", When::WhenDone);
    let (_, q) = chat.question().await;
    println!("ROW refused first: {}", api.asked.lock().unwrap().len() > 1);
    assert_eq!(shown(&q), (QuestionKind::Plan, Some(PLAN)));
}

/// Real models like to add a line, before the plan or after it, and look at a file in between.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn seen_with_a_line_beside_it() {
    const LINE: &str = "Let me know if this looks right.";
    let place = Place::new();
    std::fs::write(place.project("a.txt"), "hello").unwrap();
    let read = tool("Read", json!({ "file_path": place.project("a.txt") }));
    let api = Api::start(vec![
        (
            "after",
            vec![says(vec![words(PLAN), words(LINE), leaves(json!({}))])],
        ),
        (
            "before",
            vec![says(vec![words(LINE), words(PLAN), leaves(json!({}))])],
        ),
        ("between", vec![says(vec![words(LINE), read]), plan(PLAN)]),
        ("only", vec![says(vec![words(LINE), leaves(json!({}))])]),
    ])
    .await;
    let both = |a: &str, b: &str| format!("{a}\n\n{b}");
    for (name, line, answers) in [
        ("after", both(PLAN, LINE), 1),
        ("before", both(LINE, PLAN), 1),
        ("between", PLAN.to_string(), 1),
        ("only", LINE.to_string(), 2),
    ] {
        let mut chat = place.chat(api.port, Setting::PlanFirst).await;
        chat.send("m", &format!("run:{name}"), When::WhenDone);
        let q = loop {
            match chat.next().await {
                Out::Step { ask, .. } => chat.say(In::Allow { ask }),
                Out::Ask { question, .. } => break question,
                out => assert!(!ended(&out), "{name}: ended without a question"),
            }
        };
        assert_eq!(
            shown(&q),
            (QuestionKind::Plan, Some(line.as_str())),
            "{name}"
        );
        assert_eq!(q.parts[0].answers.len(), answers, "{name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn asked_for_again_when_there_is_none() {
    let place = Place::new();
    let none = says(vec![leaves(json!({}))]);
    let api = Api::start(vec![("plan", vec![none, plan(PLAN)])]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:plan", When::WhenDone);
    let (ask, q) = chat.question().await;
    assert_eq!(shown(&q), (QuestionKind::Choice, None), "{q:?}");
    let again = q.parts[0].answers[0].id.clone();
    chat.say(answer(ask, Some(&again), None));
    let (_, q) = chat.question().await;
    assert_eq!(shown(&q), (QuestionKind::Plan, Some(PLAN)));
    assert!(api.heard("The user saw no plan"));
}

/// Claude ends while the question is open. In the next one the model still has its plan.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn known_after_a_restart() {
    let place = Place::new();
    let api = Api::start(vec![("plan", vec![plan(PLAN)])]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:plan", When::WhenDone);
    chat.question().await;
    let session = chat.session();
    // As the engine does it: what the user saw goes along, for when Claude didn't save it.
    let said = chat.bodies().filter_map(|b| match b {
        Body::Agent { text, .. } => Some(text.clone()),
        _ => None,
    });
    let said: Vec<String> = said.collect();
    assert_eq!(said, [PLAN]);
    kill(chat.number).await;
    chat.gone().await;
    let before = api.asked.lock().unwrap().len();
    let mut how = place.how(api.port, Setting::AskMe);
    (how.resume, how.said) = (Some(session), said);
    let mut chat = Chat::start(how).await;
    chat.send("n", "The plan is good. Start with it.", When::WhenDone);
    chat.allow_all().await;
    let asked = api.asked.lock().unwrap();
    assert!(asked.len() > before);
    let all = asked.last().unwrap()["messages"].to_string();
    assert_eq!(all.matches("MARK-PLAN").count(), 1, "{all}");
}

// ---------- a plan file that is older than the plan (from 2.1.352)

/// Claude tries the input, is refused, writes its file, and the user wants the plan changed. Then `rest` happens, and the user
/// has to see `want` and start with it. After that Claude must have heard that same plan, and its file must say the same.
/// `restart`: Savrion is new in between, so it knows nothing of the first plan.
/// False: Claude Code refused it itself, so the user wasn't asked.
async fn after_an_old_file(rest: Vec<Says>, want: &str, restart: bool) -> bool {
    let place = Place::new();
    let write = tool("Write", json!({ "file_path": PLAN_FILE, "content": PLAN }));
    let first = [
        says(vec![leaves(json!({ "plan": PLAN }))]),
        says(vec![write]),
        says(vec![leaves(json!({}))]),
    ];
    let whole = first.iter().chain(&rest).cloned().collect();
    let api = Api::start(vec![("plan", whole), ("rest", rest)]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:plan", When::WhenDone);
    let (ask, q) = chat.question().await;
    assert_eq!(
        shown(&q),
        (QuestionKind::Plan, Some(PLAN)),
        "the first plan"
    );
    if restart {
        let session = chat.session();
        kill(chat.number).await;
        chat.gone().await;
        let mut how = place.how(api.port, Setting::PlanFirst);
        how.resume = Some(session);
        chat = Chat::start(how).await;
        chat.send("n", "Only wash it. run:rest", When::WhenDone);
    } else {
        chat.say(answer(ask, None, Some("Only wash it")));
    }
    let (ask, q) = loop {
        match chat.next().await {
            Out::Ask { ask, question, .. } => break (ask, question),
            Out::Body { body, .. } if turn_ends(&body) => {
                println!("ROW no question, Claude Code refused it");
                return false;
            }
            _ => {}
        }
    };
    let line = q.parts[0].line.clone().unwrap_or_default();
    println!("ROW the user sees: {}", marks(&line));
    let sent_back = api.heard("The user was not asked yet");
    println!("ROW Claude was sent back once: {sent_back}");
    chat.say(answer(ask, Some("start"), None));
    chat.allow_all().await;
    let asked = api.asked.lock().unwrap();
    let last = asked.last().unwrap()["messages"].as_array().unwrap();
    let last = last.last().unwrap().to_string();
    let file = plan_file(asked.last().unwrap()).expect("no plan file");
    let file = std::fs::read_to_string(file).unwrap();
    println!(
        "ROW after Start Claude hears: {}, its file: {}",
        marks(&last),
        marks(&file)
    );
    println!(
        "ROW word for word: {}",
        last.chars().take(700).collect::<String>()
    );
    assert_eq!((q.kind, line.as_str()), (QuestionKind::Plan, want));
    assert_eq!(marks(&last), marks(want), "Claude heard another plan");
    assert_eq!(file.trim(), want, "the file has another plan");
    true
}

/// Which of the two plans are in there.
fn marks(text: &str) -> String {
    let all = ["MARK-PLAN", "MARK-NEW"];
    all.into_iter()
        .filter(|m| text.contains(m))
        .collect::<Vec<_>>()
        .join(" and ")
}

fn writes_new() -> Says {
    says(vec![tool(
        "Write",
        json!({ "file_path": PLAN_FILE, "content": NEW }),
    )])
}

/// As our note asks. Claude hears that its file is old, and writes it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_and_the_new_plan_is_an_answer() {
    let rest = vec![plan(NEW), writes_new(), says(vec![leaves(json!({}))])];
    assert!(after_an_old_file(rest, NEW, false).await);
}

/// It doesn't write the file, and only says the plan again. Nobody knows for sure that it is one, so the file keeps its own.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_that_is_never_written_again() {
    let rest = vec![plan(NEW), plan(NEW)];
    assert!(after_an_old_file(rest, &both(PLAN, NEW), false).await);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_and_savrion_is_new() {
    let rest = vec![plan(NEW), plan(NEW)];
    assert!(after_an_old_file(rest, &both(PLAN, NEW), true).await);
}

/// The model gives the new one in the input, as an older Savrion asked for. Claude Code puts its old file over it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_and_the_new_plan_is_in_the_input() {
    let new = says(vec![leaves(json!({ "plan": NEW }))]);
    assert!(after_an_old_file(vec![new], NEW, false).await);
}

/// It writes its whole plan to the file, and gives only a few words in the input.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn new_file_and_a_few_words_in_the_input() {
    let few = "See the plan file.";
    let rest = vec![writes_new(), says(vec![leaves(json!({ "plan": few }))])];
    assert!(after_an_old_file(rest, &both(NEW, few), false).await);
}

/// The same, but its answers come in one piece, so nobody can see that plan pass by. Claude is asked, and writes its file.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_and_an_answer_in_one_piece() {
    let mut new = says(vec![leaves(json!({ "plan": NEW }))]);
    new.error = Some(CUT);
    let rest = vec![new, writes_new(), says(vec![leaves(json!({}))])];
    assert!(after_an_old_file(rest, NEW, false).await);
}

/// The same, but the plan didn't change and Claude says why. Those words never take the place of the plan in its file.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn an_explanation_never_replaces_the_plan() {
    let why = "The plan is the same.\n\nI only looked.\n\nNothing changed.";
    let mut asks = says(vec![leaves(json!({}))]);
    asks.error = Some(CUT);
    let rest = vec![asks, says(vec![words(why), leaves(json!({}))])];
    assert!(after_an_old_file(rest, &both(PLAN, why), false).await);
}

/// Claude's own way: it writes the file again and asks.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_that_is_written_again_at_once() {
    let rest = vec![writes_new(), says(vec![leaves(json!({}))])];
    assert!(after_an_old_file(rest, NEW, false).await);
}

/// The plan stays the same, and Claude only says why. Nobody but Claude knows that, so both show.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_that_is_still_the_plan() {
    let why = "It needs both.\n\nThe wood is old.\n\nSo I keep the plan.";
    let rest = vec![
        says(vec![words(why), leaves(json!({}))]),
        says(vec![leaves(json!({}))]),
    ];
    assert!(after_an_old_file(rest, &both(PLAN, why), false).await);
}

/// A few words can be about the plan or change it. The user sees both, and both are approved.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn old_file_and_a_few_words() {
    let few = "MARK-NEW: only wash it, and leave the paint.";
    let rest = vec![says(vec![words(few), leaves(json!({}))])];
    assert!(after_an_old_file(rest, &both(PLAN, few), false).await);
}

/// Says nothing about right or wrong: what a version does with a plan in the input.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn what_a_version_does() {
    let place = Place::new();
    let old = says(vec![leaves(json!({ "plan": PLAN }))]);
    let api = Api::start(vec![("plan", vec![old])]).await;
    let mut chat = place.chat(api.port, Setting::PlanFirst).await;
    chat.send("m", "run:plan", When::WhenDone);
    let what = loop {
        match chat.next().await {
            Out::Ask { question, .. } => {
                let there = question.parts[0].line.as_deref() == Some(PLAN);
                break if there {
                    "asks with the plan"
                } else {
                    "asks WITHOUT the plan"
                };
            }
            Out::Body { body, .. } if turn_ends(&body) => break "refuses it",
            _ => {}
        }
    };
    println!("ROW a plan in the input: {what}");
}
