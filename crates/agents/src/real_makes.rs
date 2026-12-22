//! A picture with a connection of the user, with the installed Claude Code: the pretend model uses our tool.

use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the installed Claude Code"]
async fn claude_has_a_picture_made_after_a_yes() {
    let one = || {
        says(vec![tool(
            "mcp__savrion__make_image",
            json!({ "prompt": "a red fox" }),
        )])
    };
    let api = Api::start(vec![
        ("draw", vec![one(), says(vec![words("done")])]),
        ("plan", vec![one(), says(vec![words("ok")])]),
    ])
    .await;
    let place = Place::new();
    let mut how = place.how(api.port, Setting::AskMe);
    how.plugs.makes = Makes {
        pictures: Some("OpenAI".into()),
        ..Makes::default()
    };
    let mut chat = Chat::start(how).await;
    chat.send("m", "run:draw", When::WhenDone);
    let (ask, step) = chat.step().await;
    assert_eq!(
        (step.kind, step.title.as_str()),
        (StepKind::Make, "Made a picture: a red fox")
    );
    assert!(!chat.all.iter().any(|o| matches!(o, Out::Make { .. })));
    chat.say(In::Allow { ask });
    let Out::Make { id, what, .. } = chat.until(|o| matches!(o, Out::Make { .. })).await else {
        unreachable!()
    };
    assert!(matches!(what, Make::Picture { words, .. } if words == "a red fox"));
    chat.say(In::Made {
        id,
        said: Box::new(MadeSaid {
            ok: true,
            line: "The picture is in the chat.".into(),
            theirs: String::new(),
        }),
    });
    chat.until(ended).await;
    assert!(api.heard("The picture is in the chat."));
    // Only what there is a connection for.
    let tools = api.asked.lock().unwrap()[0]["tools"].to_string();
    assert!(tools.contains("mcp__savrion__make_image") && !tools.contains("mcp__savrion__speak"));

    chat.set(Some(Setting::PlanFirst), None, None);
    chat.send("n", "run:plan", When::WhenDone);
    chat.until(ended).await;
    let made = chat.all.iter().filter(|o| matches!(o, Out::Make { .. }));
    assert_eq!(made.count(), 1, "nothing more is made in Plan first");
}
