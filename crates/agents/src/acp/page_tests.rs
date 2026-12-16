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
