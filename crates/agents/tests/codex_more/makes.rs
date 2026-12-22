//! A picture with a connection of the user, and a model of OpenRouter, with the installed Codex: both without a setting of the
//! user, and without a key.

use super::*;
use agents::{MadeSaid, Make, Makes, Through};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Codex"]
async fn codex_has_a_picture_made_and_uses_openrouter() {
    let work = vec![
        vec![call("make_image", json!({ "prompt": "a red fox" }))],
        vec![say("done")],
    ];
    // What the user's own settings point at, and the gate.
    let own = Api::start(vec![]).await;
    let gate = Api::start(vec![("draw", work)]).await;
    let place = Place::plain(&own);
    let mut how = place.how(Setting::AskMe);
    how.model = Some("openrouter:z-ai/glm-5.4".into());
    how.plugs.through = Some(Through {
        address: format!("http://127.0.0.1:{}", gate.port),
        word: "word-of-this-chat".into(),
    });
    how.plugs.makes = Makes {
        pictures: Some("OpenAI".into()),
        ..Makes::default()
    };
    let mut chat = Chat::start(how).await;
    chat.send("m", "run:draw", When::WhenDone);
    let (mut asked, mut made) = (None, None);
    let end = loop {
        match chat.next().await {
            Out::Step { ask, step, .. } => {
                assert!(made.is_none(), "nothing before the yes");
                asked = Some((step.kind, step.title));
                chat.tell(In::Allow { ask });
            }
            Out::Make { id, what, .. } => {
                made = Some(what);
                let said = MadeSaid {
                    ok: true,
                    line: "The picture is in the chat.".into(),
                    theirs: String::new(),
                };
                chat.tell(In::Made {
                    id,
                    said: Box::new(said),
                });
            }
            Out::Body { body, .. } if turn_ends(&body) => break body,
            Out::Gone { problem } => panic!("gone: {problem:?} {:#?}", chat.all),
            _ => {}
        }
    };
    assert!(matches!(end, Body::TurnDone { .. }), "{end:?}");
    assert_eq!(
        asked,
        Some((StepKind::Make, "Made a picture: a red fox".into()))
    );
    assert!(matches!(made, Some(Make::Picture { words, .. }) if words == "a red fox"));
    assert!(gate.told().contains("The picture is in the chat."));
    assert_eq!(gate.asked.lock().unwrap()[0]["model"], "z-ai/glm-5.4");
    assert!(own.asked.lock().unwrap().is_empty());
    // It also looks that nothing of the user changed.
    chat.close(&place).await;
}
