use super::*;

/// Only agents whose fallback behavior has been verified. A main model list
/// alone does not establish support for choosing models for new helpers.
pub fn subagent_models(kind: AgentKind) -> &'static [&'static str] {
    match kind {
        AgentKind::Fake => &["fake", "fake-effort"],
        AgentKind::Claude | AgentKind::Codex | AgentKind::OpenCode | AgentKind::Acp(_) => &[],
    }
}

/// Same as `start`, with a fallback for new helpers in this session only.
/// Reject an unavailable selection before opening any process.
pub async fn start_with_subagent_model(
    kind: AgentKind,
    how: Start,
    choice: Option<String>,
) -> Result<Session, Problem> {
    if choice
        .as_deref()
        .is_some_and(|id| !subagent_models(kind).contains(&id))
    {
        return Err(problem(
            ProblemKind::Other,
            "This agent can't use that model for new subagents. Let the agent choose.",
            None,
        ));
    }
    match kind {
        AgentKind::Claude => claude::start(how).await,
        AgentKind::Fake => Ok(fake::start(how, choice)),
        AgentKind::Codex => codex::start(how).await,
        AgentKind::OpenCode | AgentKind::Acp(_) => acp::start(kind, how).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subagent_models_require_confirmed_support_and_exact_ids() {
        let custom = AgentKind::Acp(AcpId::new("example").unwrap());
        for kind in [
            AgentKind::Claude,
            AgentKind::Codex,
            AgentKind::OpenCode,
            custom,
        ] {
            assert!(subagent_models(kind).is_empty());
        }
        assert_eq!(subagent_models(AgentKind::Fake), ["fake", "fake-effort"]);
    }

    fn recording(folder: &std::path::Path, story: &str) -> Start {
        Start {
            cwd: folder.into(),
            setting: Setting::Automatic,
            model: Some("fake".into()),
            effort: None,
            real: false,
            resume: None,
            fork: false,
            aside: false,
            at: None,
            plugs: Default::default(),
            money: false,
            said: vec![],
            env: vec![
                ("SAVRION_FAKE_SPEED".into(), "200".into()),
                ("SAVRION_FAKE".into(), story.into()),
            ],
        }
    }

    #[tokio::test]
    async fn subagent_model_rejects_unknown_and_injected_values() {
        let dir = tempfile::tempdir().unwrap();
        for model in ["", " fake", "fake\n", "--model=other", "fake\"\\", "other"] {
            let how = recording(dir.path(), "plan");
            let result = start_with_subagent_model(AgentKind::Fake, how, Some(model.into())).await;
            assert!(result.is_err());
        }
    }

    async fn first_model(story: &str, choice: Option<&str>, nested: bool) -> Option<String> {
        let dir = tempfile::tempdir().unwrap();
        let how = recording(dir.path(), story);
        let mut s = start_with_subagent_model(AgentKind::Fake, how, choice.map(String::from))
            .await
            .unwrap();
        s.tx.send(In::Send {
            id: "one".into(),
            text: story.into(),
            files: vec![],
            when: When::WhenDone,
        })
        .unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(out) = s.rx.recv().await {
                match out {
                    Out::Body {
                        body: Body::HelperStarted { model, parent, .. },
                        ..
                    } if parent.is_some() == nested => return model,
                    Out::Step { ask, .. } => s.tx.send(In::Allow { ask }).unwrap(),
                    _ => {}
                }
            }
            panic!("recording ended without a helper")
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn subagent_model_is_per_session_and_explicit_choices_win() {
        let (none, selected, explicit) = tokio::join!(
            first_model("plan", None, false),
            first_model("plan", Some("fake-effort"), false),
            first_model("subagents", Some("fake"), false),
        );
        assert_eq!(none, None);
        assert_eq!(selected.as_deref(), Some("fake-effort"));
        assert_eq!(explicit.as_deref(), Some("claude-sonnet-5"));
    }

    #[tokio::test]
    async fn subagent_model_nested_explicit_choice_also_wins() {
        // The text reviewer uses Sonnet. Its Dutch reviewer asks for Haiku.
        // Neither the parent role nor the task default replaces that choice.
        let nested = first_model("subagents", Some("fake-effort"), true).await;
        assert_eq!(nested.as_deref(), Some("claude-haiku-5"));
    }
}
