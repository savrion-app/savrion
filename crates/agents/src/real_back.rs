//! Going back to an earlier message with the installed Claude Code: what came after it never reaches the model again.

use super::*;

/// The place that was told just before this message was read.
fn place_of(chat: &Chat, id: &str) -> Option<String> {
    let read = chat
        .all
        .iter()
        .position(|o| *o == Out::Read { id: id.into() })
        .unwrap();
    let before = chat.all[..read].iter().rev();
    before
        .take_while(|o| !matches!(o, Out::Read { .. }))
        .find_map(|o| match o {
            Out::Point { at, whole } => {
                assert!(*whole);
                Some(at.clone())
            }
            _ => None,
        })
}

fn last(api: &Api) -> String {
    let all = api.asked.lock().unwrap();
    all.last().unwrap()["messages"].to_string()
}

async fn closed(mut chat: Chat) {
    chat.say(In::Close);
    chat.gone().await;
}

async fn cut(place: &Place, api: &Api, session: &str, at: &str) -> Chat {
    let mut how = place.how(api.port, Setting::AskMe);
    (how.resume, how.fork, how.at) = (Some(session.into()), true, Some(at.into()));
    Chat::start(how).await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn claude_forgets_what_came_after() {
    let place = Place::new();
    let work = vec![
        says(vec![words("ANSWER-TWO"), bash("echo STEP-TWO")]),
        says(vec![words("END-TWO")]),
    ];
    let api = Api::start(vec![
        ("one", vec![says(vec![words("ANSWER-ONE")])]),
        ("two", work),
    ])
    .await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    for (id, text) in [
        ("a", "FIRST run:one"),
        ("b", "SECOND run:two"),
        ("c", "THIRD"),
    ] {
        chat.send(id, text, When::WhenDone);
        chat.allow_all().await;
    }
    assert_eq!(
        place_of(&chat, "a"),
        None,
        "there is nothing before the first one"
    );
    let (two, three) = (place_of(&chat, "b").unwrap(), place_of(&chat, "c").unwrap());
    let session = chat.session();
    closed(chat).await;

    // Just before the third: the second one and its step are still known.
    let mut chat = cut(&place, &api, &session, &three).await;
    chat.send("d", "FOURTH", When::WhenDone);
    chat.allow_all().await;
    let heard = last(&api);
    for there in [
        "FIRST",
        "ANSWER-ONE",
        "SECOND",
        "STEP-TWO",
        "END-TWO",
        "FOURTH",
    ] {
        assert!(heard.contains(there), "{there}: {heard}");
    }
    assert!(!heard.contains("THIRD"), "{heard}");
    assert_eq!(place_of(&chat, "d"), Some(three.clone()));
    let second = chat.session();
    assert_ne!(second, session);
    closed(chat).await;

    // Back again, in the chat that went back already, to a place from before both.
    let mut chat = cut(&place, &api, &second, &two).await;
    chat.send("e", "FIFTH", When::WhenDone);
    chat.allow_all().await;
    let heard = last(&api);
    assert!(
        heard.contains("FIRST") && heard.contains("ANSWER-ONE") && heard.contains("FIFTH"),
        "{heard}"
    );
    for gone in ["SECOND", "TWO", "THIRD", "FOURTH"] {
        assert!(!heard.contains(gone), "{gone}: {heard}");
    }
    let third = chat.session();
    closed(chat).await;

    // And everything that was left is still whole in the first one.
    let mut how = place.how(api.port, Setting::AskMe);
    how.resume = Some(session.clone());
    let mut chat = Chat::start(how).await;
    chat.send("f", "SIXTH", When::WhenDone);
    chat.allow_all().await;
    let heard = last(&api);
    assert!(
        heard.contains("END-TWO") && heard.contains("THIRD") && heard.contains("SIXTH"),
        "{heard}"
    );
    assert!(
        !heard.contains("FOURTH") && !heard.contains("FIFTH"),
        "{heard}"
    );
    // It went on in a new process, and still knows where it was.
    assert!(place_of(&chat, "f").is_some());
    closed(chat).await;
    assert!(third != session && third != second);
}

/// A message while it works: the place is after the step before it. A summary is another matter: Claude puts the newest
/// messages after it, so a place from before can come with a summary of what came later. The engine doesn't go back there
/// (`task/back.rs`).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn claude_goes_back_to_the_middle_of_a_turn() {
    let place = Place::new();
    let work = vec![
        says(vec![bash("sleep 3; echo STEP-ONE")]),
        says(vec![words("END-ONE")]),
    ];
    let api = Api::start(vec![("work", work)]).await;
    let mut chat = place.chat(api.port, Setting::AskMe).await;
    chat.send("a", "FIRST run:work", When::WhenDone);
    let ask = loop {
        if let Out::Step { ask, .. } = chat.next().await {
            break ask;
        }
    };
    chat.say(In::Allow { ask });
    chat.send("b", "IN-BETWEEN", When::AfterStep);
    chat.allow_all().await;
    let middle = place_of(&chat, "b").unwrap();
    chat.send("d", "AFTER-IT", When::WhenDone);
    chat.allow_all().await;
    let session = chat.session();
    closed(chat).await;

    let mut chat = cut(&place, &api, &session, &middle).await;
    chat.send("e", "OTHER", When::WhenDone);
    chat.allow_all().await;
    let heard = last(&api);
    assert!(
        heard.contains("STEP-ONE") && heard.contains("OTHER"),
        "{heard}"
    );
    assert!(
        !heard.contains("IN-BETWEEN") && !heard.contains("AFTER-IT"),
        "{heard}"
    );
    closed(chat).await;

    let mut chat = cut(
        &place,
        &api,
        &session,
        "11111111-2222-4333-8444-555555555555",
    )
    .await;
    chat.send("f", "NOWHERE", When::WhenDone);
    assert_eq!(
        chat.gone().await.map(|p| p.kind),
        Some(ProblemKind::ChatLost)
    );
}
