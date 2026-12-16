//! Going back to an earlier message with the installed Codex: what came after it never reaches the model again.

use super::*;

/// The place that was told just before this message was read, and if it's whole.
fn place_of(chat: &Chat, id: &str) -> Option<(String, bool)> {
    let read = chat
        .all
        .iter()
        .position(|o| *o == Out::Read { id: id.into() })
        .unwrap();
    match read.checked_sub(1).map(|i| &chat.all[i]) {
        Some(Out::Point { at, whole }) => Some((at.clone(), *whole)),
        _ => None,
    }
}

fn ends(o: &Out) -> bool {
    matches!(
        o,
        Out::Body {
            body: Body::TurnDone { .. } | Body::TurnFailed { .. } | Body::TurnStopped { .. },
            helper: None
        }
    )
}

async fn cut(place: &Place, session: &str, at: &str) -> Chat {
    let mut how = place.how(Setting::AskMe);
    (how.resume, how.fork, how.at) = (Some(session.into()), true, Some(at.into()));
    Chat::start(how).await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn codex_forgets_what_came_after() {
    let work = vec![vec![run("echo STEP-TWO")], vec![say("END-TWO")]];
    let api = Api::start(vec![("one", vec![vec![say("ANSWER-ONE")]]), ("two", work)]).await;
    let place = Place::plain(&api);
    let mut chat = place.chat(Setting::AskMe).await;
    for (id, text) in [
        ("a", "FIRST run:one"),
        ("b", "SECOND run:two"),
        ("c", "THIRD"),
    ] {
        chat.send(id, text, When::WhenDone);
        chat.play(|_| true).await;
    }
    assert_eq!(
        place_of(&chat, "a"),
        None,
        "there is nothing before the first one"
    );
    let (two, three) = (place_of(&chat, "b").unwrap(), place_of(&chat, "c").unwrap());
    assert!(two.1 && three.1);
    let session = chat.session();
    chat.close(&place).await;

    let mut chat = cut(&place, &session, &three.0).await;
    chat.send("d", "FOURTH", When::WhenDone);
    chat.play(|_| true).await;
    let heard = api.told();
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
    let again = place_of(&chat, "d").unwrap();
    println!("the place in the old chat is {three:?}, and in the new one {again:?}");
    let second = chat.session();
    assert_ne!(second, session);
    chat.close(&place).await;

    // Back again, in the chat that went back already. The place is what that chat told of itself.
    let mut chat = cut(&place, &second, &again.0).await;
    chat.send("x", "OTHER", When::WhenDone);
    chat.play(|_| true).await;
    let heard = api.told();
    assert!(
        heard.contains("END-TWO") && heard.contains("OTHER"),
        "{heard}"
    );
    assert!(
        !heard.contains("FOURTH") && !heard.contains("THIRD"),
        "{heard}"
    );
    chat.close(&place).await;

    // To a place from before both, in the first chat.
    let mut chat = cut(&place, &session, &two.0).await;
    chat.send("e", "FIFTH", When::WhenDone);
    chat.play(|_| true).await;
    let heard = api.told();
    assert!(
        heard.contains("FIRST") && heard.contains("ANSWER-ONE") && heard.contains("FIFTH"),
        "{heard}"
    );
    for gone in ["SECOND", "TWO", "THIRD", "FOURTH"] {
        assert!(!heard.contains(gone), "{gone}: {heard}");
    }
    chat.close(&place).await;

    let mut how = place.how(Setting::AskMe);
    how.resume = Some(session.clone());
    let mut chat = Chat::start(how).await;
    chat.send("f", "SIXTH", When::WhenDone);
    chat.play(|_| true).await;
    let heard = api.told();
    assert!(
        heard.contains("END-TWO") && heard.contains("THIRD") && heard.contains("SIXTH"),
        "{heard}"
    );
    assert!(
        !heard.contains("FOURTH") && !heard.contains("FIFTH"),
        "{heard}"
    );
    chat.close(&place).await;

    let mut chat = cut(&place, &session, "019b0000-0000-7000-8000-000000000000").await;
    chat.send("g", "NOWHERE", When::WhenDone);
    let gone = chat.gone().await;
    println!("{gone:?}");
    assert_eq!(gone.map(|p| p.kind), Some(ProblemKind::ChatLost));
}

/// A message while it works comes after a turn that isn't over, and a summary stands in between.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn codex_goes_back_before_the_turn_and_past_a_summary() {
    let work = vec![
        vec![run("Start-Sleep 3; echo STEP-TWO")],
        vec![say("END-TWO")],
    ];
    let api = Api::start(vec![("one", vec![vec![say("ANSWER-ONE")]]), ("two", work)]).await;
    let place = Place::plain(&api);
    let mut chat = place.chat(Setting::AskMe).await;
    chat.send("a", "FIRST run:one", When::WhenDone);
    chat.play(|_| true).await;
    chat.send("b", "SECOND run:two", When::WhenDone);
    let step = chat.until(|o| matches!(o, Out::Step { .. })).await;
    let Out::Step { ask, .. } = step else {
        unreachable!()
    };
    chat.tell(In::Allow { ask });
    chat.send("c", "IN-BETWEEN", When::AfterStep);
    chat.play(|_| true).await;
    let (two, middle) = (place_of(&chat, "b").unwrap(), place_of(&chat, "c").unwrap());
    assert_eq!((two.1, middle.1), (true, false));
    assert_eq!(two.0, middle.0, "before the turn that it came in");
    let session = chat.session();
    chat.send("s", "/compact", When::WhenDone);
    chat.play(|_| true).await;
    chat.send("d", "AFTER-IT", When::WhenDone);
    chat.play(|_| true).await;
    chat.close(&place).await;

    let mut chat = cut(&place, &session, &middle.0).await;
    chat.send("e", "OTHER", When::WhenDone);
    chat.until(ends).await;
    let heard = api.told();
    assert!(
        heard.contains("ANSWER-ONE") && heard.contains("OTHER"),
        "{heard}"
    );
    for gone in ["SECOND", "IN-BETWEEN", "AFTER-IT"] {
        assert!(!heard.contains(gone), "{gone}: {heard}");
    }
    chat.close(&place).await;
}
