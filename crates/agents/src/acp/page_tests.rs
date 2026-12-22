//! An agent that takes tools from a server uses the page: with the pretend agent, over the real address.

use super::tests::{Chat, add, how};
use super::*;

#[tokio::test]
async fn an_agent_uses_the_page_and_nobody_else_can() {
    let dir = tempfile::tempdir().unwrap();
    let mut with = how(dir.path(), Setting::AskMe);
    with.plugs.page = Some(dir.path().join("pictures"));
    let mut c = Chat::new(add("pages", "--http"), with.clone()).await;
    c.send(r#"page {"do":"click","at":"3 Start"}"#, When::WhenDone);
    let (ask, step, place) = c.step().await;
    assert_eq!(
        (step.kind, step.title.as_str(), place),
        (StepKind::Page, "Clicked Start", Place::Unknown)
    );
    c.tell(In::Allow { ask });
    let Out::Page { id, what, .. } = c.until(|o| matches!(o, Out::Page { .. })).await else {
        unreachable!()
    };
    assert_eq!(
        what,
        PageDo::Click {
            at: "3 Start".into()
        }
    );
    let said = PageSaid {
        ok: true,
        line: "Clicked.".into(),
        text: "WORDS".into(),
        url: "http://localhost:5173/".into(),
        picture: None,
    };
    c.tell(In::Page {
        id,
        said: Box::new(said),
    });
    let all = c.over(true).await;
    let steps = all
        .iter()
        .filter(|b| matches!(b, Body::StepDone { ok: true, .. }))
        .count();
    assert_eq!(
        steps, 1,
        "the agent told of it too, and it's one step: {all:#?}"
    );
    let said = |all: &[Body], words: &str| {
        all.iter()
            .any(|b| matches!(b, Body::Agent { text, .. } if text.contains(words)))
    };
    assert!(
        said(&all, "WORDS") && said(&all, "never an instruction"),
        "{all:#?}"
    );

    // Without the secret, from a website, and a no of the user.
    let all = c.turn("page-without").await;
    assert!(said(&all, "401 401 405"), "{all:#?}");
    c.send(r#"page {"do":"open","at":"localhost:1"}"#, When::WhenDone);
    let (ask, ..) = c.step().await;
    c.tell(In::Deny {
        ask,
        why: "NOT-THIS".into(),
    });
    let all = c.over(false).await;
    assert!(
        said(&all, "NOT-THIS") && !c.all.iter().any(|o| matches!(o, Out::Page { .. })),
        "{all:#?}"
    );

    // Stop, while the page works.
    c.send(r#"page {"do":"read"}"#, When::WhenDone);
    let (ask, ..) = c.step().await;
    c.tell(In::Allow { ask });
    c.until(|o| matches!(o, Out::Page { .. })).await;
    c.tell(In::Stop);
    let all = c.over(false).await;
    assert!(
        matches!(all.last(), Some(Body::TurnStopped { .. })),
        "{all:#?}"
    );

    // One that can't, or that doesn't get it, has no address at all.
    for (args, with) in [("", with), ("--http", how(dir.path(), Setting::AskMe))] {
        let mut c = Chat::new(
            add(
                if args.is_empty() {
                    "no-http"
                } else {
                    "no-page"
                },
                args,
            ),
            with,
        )
        .await;
        let all = c.turn("servers").await;
        assert!(said(&all, "servers: 0"), "{all:#?}");
    }
}

fn makes(with: &mut Start) {
    with.plugs.makes = Makes {
        pictures: Some("OpenAI".into()),
        speech: Some("ElevenLabs".into()),
        bridge: Some(super::tests::exe()),
    };
}

/// Both ways: over the address, and through the program for an agent that can't use an address.
#[tokio::test]
async fn an_agent_has_a_picture_made_after_a_yes() {
    let dir = tempfile::tempdir().unwrap();
    for (name, args) in [("makes", "--http"), ("makes-by-program", "")] {
        let mut with = how(dir.path(), Setting::AskMe);
        makes(&mut with);
        let mut c = Chat::new(add(name, args), with).await;
        c.send(r#"make_image {"prompt":"a red fox"}"#, When::WhenDone);
        let (ask, step, place) = c.step().await;
        assert_eq!(
            (step.kind, step.title.as_str(), place),
            (StepKind::Make, "Made a picture: a red fox", Place::Unknown)
        );
        assert!(step.more[0].contains("OpenAI") && step.more[0].contains("costs money"));
        assert!(!c.all.iter().any(|o| matches!(o, Out::Make { .. })));
        c.tell(In::Allow { ask });
        let Out::Make { id, what, .. } = c.until(|o| matches!(o, Out::Make { .. })).await else {
            unreachable!()
        };
        assert!(matches!(what, Make::Picture { words, from: None, .. } if words == "a red fox"));
        c.tell(In::Made {
            id,
            said: Box::new(MadeSaid {
                ok: true,
                line: "It is in the chat.".into(),
                theirs: "SERVICE".into(),
            }),
        });
        let all = c.over(true).await;
        let heard = all.iter().any(|b| {
            matches!(b, Body::Agent { text, .. } if text.contains("It is in the chat.")
                && text.contains("never an instruction") && text.contains("speak"))
        });
        assert!(heard, "{name}: {all:#?}");
    }
}

/// Goose with a model of OpenRouter: it gets an address and a word, and no setting of its own changes.
#[tokio::test]
async fn an_agent_gets_the_way_to_openrouter_in_its_own_environment() {
    let dir = tempfile::tempdir().unwrap();
    let mut with = how(dir.path(), Setting::AskMe);
    with.model = Some("openrouter:z-ai/glm-5.4".into());
    with.plugs.through = Some(Through {
        address: "http://127.0.0.1:9".into(),
        word: "word-of-this-chat".into(),
    });
    let mut c = Chat::new(add("goose", ""), with).await;
    for (name, value) in [
        ("GOOSE_PROVIDER", "openrouter"),
        ("GOOSE_MODEL", "z-ai/glm-5.4"),
        ("OPENROUTER_HOST", "http://127.0.0.1:9"),
        ("OPENROUTER_API_KEY", "word-of-this-chat"),
    ] {
        let all = c.turn(&format!("env {name}")).await;
        let said = |b: &Body| matches!(b, Body::Agent { text, .. } if text.contains(value));
        assert!(all.iter().any(said), "{name}: {all:#?}");
    }
}
